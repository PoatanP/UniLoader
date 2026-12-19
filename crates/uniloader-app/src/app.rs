use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use uniloader_core::catalog::{self, Hit, Kind, Query, Sort, Source, Update};
use uniloader_core::curseforge::{instance_import, manifest};
use uniloader_core::instance::{Instance, Library, ModSource, Origin, Theme};
use uniloader_core::launch::auth::{self, Accounts, DeviceCode};
use uniloader_core::launch::java::{self, JavaInstall};
use uniloader_core::launch::{self as launcher, version::GameRoot};
use uniloader_core::loader::{Loader, LoaderKind};
use uniloader_core::modrinth::api::CategoryTag;
use uniloader_core::modrinth::app_import::{self, AppProfile};
use uniloader_core::{modrinth, paths};

use crate::icons::Icons;
use crate::jobs::{Jobs, Outcome};
use crate::theme::{self as t, Glyph};

#[derive(PartialEq, Clone, Copy)]
enum View {
    Home,
    Library,
    Instance,
    Browse,
}

#[derive(PartialEq, Clone, Copy)]
enum InstTab {
    Mods,
    Settings,
}

#[derive(PartialEq, Clone, Copy)]
enum LibTab {
    All,
    Downloaded,
    Custom,
}

#[derive(PartialEq, Clone, Copy)]
enum LibSort {
    Name,
    LastPlayed,
    PlayTime,
    GameVersion,
}

#[derive(PartialEq, Clone, Copy)]
enum LibGroup {
    None,
    Loader,
    GameVersion,
    Source,
}

#[derive(PartialEq, Clone, Copy)]
enum ColorTarget {
    Accent,
    Tint,
}

#[derive(PartialEq, Clone, Copy)]
enum SettingsTab {
    Appearance,
    Account,
    CurseForge,
    Privacy,
    Java,
    Defaults,
    Resources,
    Import,
    Themes,
}

#[derive(PartialEq, Clone, Copy)]
enum ModFilter {
    All,
    Updates,
    Disabled,
    Unknown,
}

struct Browse {
    text: String,
    kind: Kind,
    curseforge: bool,
    modrinth: bool,
    match_instance: bool,
    hits: Vec<Hit>,
    total: u64,
    page_total: u64,
    page: u32,
    searched: bool,
    /// Kind the current results were searched for.
    results_kind: Kind,
    sort: Sort,
    page_size: u32,
    categories: BTreeSet<String>,
    client_side: bool,
    server_side: bool,
    open_source: bool,
    game_version: Option<String>,
    loader: Option<LoaderKind>,
    /// Sidebar sections the user collapsed.
    collapsed: HashSet<&'static str>,
    all_versions: bool,
}

/// A message shown at the top of the window until dismissed.
struct Notice {
    text: String,
    error: bool,
    links: Vec<(String, String)>,
}

struct CfImport {
    found: Vec<(PathBuf, String, bool)>,
    root: PathBuf,
}

struct NewInstance {
    name: String,
    mc: String,
    loader: LoaderKind,
    loader_version: String,
}

pub struct App {
    library: Library,
    instances: Vec<Instance>,
    selected: Option<usize>,
    view: View,
    inst_tab: InstTab,
    browse: Browse,
    jobs: Jobs,
    icons: Icons,
    notices: Vec<Notice>,
    updates: Option<(PathBuf, Vec<Update>)>,
    mod_filter: String,
    mod_view: ModFilter,
    lib_filter: String,
    lib_tab: LibTab,
    settings_tab: SettingsTab,
    home_packs: Vec<Hit>,
    home_requested: bool,
    cf_import: Option<CfImport>,
    new_instance: Option<NewInstance>,
    mc_versions: Vec<String>,
    versions_requested: bool,
    settings_key: String,
    /// The last key sent to CurseForge for a check, so it's checked once.
    cf_key_checked: Option<String>,
    settings_client_id: String,
    settings_memory: u32,
    instances_root: PathBuf,
    accounts: Accounts,
    device_code: Option<DeviceCode>,
    running_games: usize,
    metadata_fetched: HashSet<PathBuf>,
    ctx: egui::Context,
    settings_open: bool,
    lib_sort: LibSort,
    lib_group: LibGroup,
    /// Category tags from Modrinth: (project type, name, svg icon).
    categories: Vec<CategoryTag>,
    /// When each running game started, for play time.
    running: HashMap<PathBuf, std::time::Instant>,
    java_found: Vec<JavaInstall>,
    java_busy: bool,
    java_edit: BTreeMap<u32, String>,
    mr_profiles: Option<Vec<(AppProfile, bool)>>,
    sizes: Option<(u64, u64)>,
    background: Option<crate::background::Background>,
    wheel_tex: Option<egui::TextureHandle>,
    logo: crate::logo::Logo,
    logo_previews: crate::logo::Previews,
    color_target: ColorTarget,
    color_stop: u8,
    logo_part: Option<u8>,
    blur_edit: Option<f32>,
    theme_name: String,
    /// Running from inside a zip (a Temp copy): offer to install.
    from_temp: bool,
    theme_rename: Option<(u64, String)>,
    theme_logos: std::collections::HashMap<u64, (uniloader_core::instance::VisualStyle, egui::TextureHandle)>,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let mut notices = Vec::new();
        let library = Library::open_default().unwrap_or_else(|e| {
            notices.push(Notice { text: format!("Couldn't read the library file: {e}"), error: true, links: vec![] });
            Library::default()
        });
        t::apply(ctx, library.prefs.theme);
        t::set_colors(ctx, colors_of(&library.prefs));
        let settings_key = library.curseforge_api_key.clone().unwrap_or_default();
        let settings_client_id = library.msa_client_id.clone().unwrap_or_default();
        let settings_memory = library.default_memory_mb.unwrap_or(4096);
        let mut app = Self {
            library,
            instances: Vec::new(),
            selected: None,
            view: View::Home,
            inst_tab: InstTab::Mods,
            browse: Browse {
                text: String::new(),
                kind: Kind::Mod,
                curseforge: true,
                modrinth: true,
                match_instance: true,
                hits: Vec::new(),
                total: 0,
                page_total: 0,
                page: 0,
                searched: false,
                results_kind: Kind::Mod,
                sort: Sort::Relevance,
                page_size: 20,
                categories: BTreeSet::new(),
                client_side: false,
                server_side: false,
                open_source: false,
                game_version: None,
                loader: None,
                collapsed: HashSet::from(["Environment", "License"]),
                all_versions: false,
            },
            jobs: Jobs::new(),
            icons: Icons::new(ctx),
            notices,
            updates: None,
            mod_filter: String::new(),
            mod_view: ModFilter::All,
            lib_filter: String::new(),
            lib_tab: LibTab::All,
            settings_tab: SettingsTab::Appearance,
            home_packs: Vec::new(),
            home_requested: false,
            cf_import: None,
            new_instance: None,
            mc_versions: Vec::new(),
            versions_requested: false,
            settings_key,
            cf_key_checked: None,
            settings_client_id,
            settings_memory,
            instances_root: paths::default_instances_dir(),
            accounts: Accounts::load(),
            device_code: None,
            running_games: 0,
            metadata_fetched: HashSet::new(),
            ctx: ctx.clone(),
            settings_open: false,
            lib_sort: LibSort::LastPlayed,
            lib_group: LibGroup::None,
            categories: Vec::new(),
            running: HashMap::new(),
            java_found: Vec::new(),
            java_busy: false,
            java_edit: BTreeMap::new(),
            mr_profiles: None,
            sizes: None,
            background: None,
            wheel_tex: None,
            logo: Default::default(),
            logo_previews: Default::default(),
            color_target: ColorTarget::Accent,
            color_stop: 0,
            logo_part: None,
            blur_edit: None,
            theme_name: String::new(),
            from_temp: crate::install::running_from_temp(),
            theme_rename: None,
            theme_logos: Default::default(),
        };
        if app.library.prefs.default_page == "library" {
            app.view = View::Library;
        }
        app.apply_download_prefs();
        app.jobs.spawn_quiet(ctx, |_| match uniloader_core::modrinth::api::Modrinth::categories() {
            Ok(c) => Outcome::Categories(c),
            Err(_) => Outcome::Categories(Vec::new()),
        });
        app.reload();
        if app.instances.is_empty() && app.library.instance_dirs.is_empty() {
            app.open_cf_import(None);
        }
        app
    }

    fn cf_key(&self) -> Option<String> {
        self.library.curseforge_api_key.clone().filter(|k| !k.trim().is_empty())
    }

    fn reload(&mut self) {
        let sel_dir = self.selected_instance().map(|i| i.dir.clone());
        let (mut ok, bad) = self.library.load_all();
        for inst in &mut ok {
            if inst.sync_mods_folder().unwrap_or(false) {
                let _ = inst.save();
            }
        }
        for (dir, e) in bad {
            self.notices.push(Notice {
                text: format!("Couldn't load {}: {e}", dir.display()),
                error: true,
                links: vec![],
            });
        }
        self.instances = ok;
        self.selected = sel_dir
            .and_then(|d| self.instances.iter().position(|i| i.dir == d))
            .or(if self.instances.is_empty() { None } else { Some(0) });
    }

    fn select_dir(&mut self, dir: &PathBuf) {
        self.selected = self.instances.iter().position(|i| &i.dir == dir);
    }

    fn selected_instance(&self) -> Option<&Instance> {
        self.selected.and_then(|i| self.instances.get(i))
    }

    fn open_instance(&mut self, idx: usize) {
        self.selected = Some(idx);
        self.view = View::Instance;
        self.inst_tab = InstTab::Mods;
        self.mod_filter.clear();
        self.mod_view = ModFilter::All;
    }

    fn info(&mut self, text: impl Into<String>) {
        let text = text.into();
        if !self.notices.iter().any(|n| n.text == text) {
            self.notices.push(Notice { text, error: false, links: vec![] });
        }
    }

    fn error(&mut self, text: impl Into<String>) {
        let text = text.into();
        // The same message again (e.g. from repeated searches) shouldn't stack up.
        if self.notices.iter().any(|n| n.text == text) {
            return;
        }
        self.notices.push(Notice { text, error: true, links: vec![] });
    }

    fn save_library(&mut self) {
        if let Err(e) = self.library.save() {
            self.error(format!("Couldn't save the library: {e}"));
        }
    }

    // ---------------------------------------------------------------- jobs

    fn handle(&mut self, out: Outcome) {
        match out {
            Outcome::Search { result, append } => {
                if append {
                    self.browse.hits.extend(result.hits);
                } else {
                    self.browse.hits = result.hits;
                }
                self.browse.total = result.total;
                self.browse.searched = true;
                for e in result.errors {
                    self.error(e);
                }
            }
            Outcome::Instance { inst, report, note } => {
                let dir = inst.dir.clone();
                if self.library.add(dir.clone()) {
                    self.save_library();
                }
                self.prewarm(vec![inst.clone()]);
                self.reload();
                self.select_dir(&dir);
                if let Some(n) = note {
                    self.info(n);
                }
                if !report.manual.is_empty() {
                    self.notices.push(Notice {
                        text: format!(
                            "{} mod(s) can't be downloaded by other apps because the author turned that off. Download them from these pages and drop them into the instance's mods folder:",
                            report.manual.len()
                        ),
                        error: false,
                        links: report.manual,
                    });
                }
            }
            Outcome::Refreshed(inst) => {
                if let Some(slot) = self.instances.iter_mut().find(|i| i.dir == inst.dir) {
                    *slot = inst;
                }
            }
            Outcome::Adopted { dirs, errors } => {
                let n = dirs.len();
                let new_dirs: Vec<PathBuf> = dirs.iter().map(|(_, c)| c.clone()).collect();
                for (src, copy) in dirs {
                    // Swap an older in-place import for UniLoader's own copy.
                    self.library.forget(&src);
                    self.library.add(copy.clone());
                    self.library.imported_from.insert(src, copy);
                }
                self.save_library();
                self.reload();
                let fresh: Vec<Instance> = self.instances.iter().filter(|i| new_dirs.contains(&i.dir)).cloned().collect();
                self.prewarm(fresh);
                self.view = View::Library;
                if n > 0 {
                    self.info(format!(
                        "Imported {n} instance(s). UniLoader keeps its own copy, so they work even if the other app removes its files."
                    ));
                }
                for e in errors {
                    self.error(e);
                }
            }
            Outcome::Updates { dir, updates } => {
                if updates.is_empty() {
                    self.info("Everything is up to date.");
                }
                self.updates = Some((dir, updates));
            }
            Outcome::HomePacks(hits) => self.home_packs = hits,
            Outcome::Versions(v) => {
                self.versions_requested = v.is_empty();
                self.mc_versions = v;
            }
            Outcome::DeviceCode(dc) => {
                let _ = open::that(&dc.verification_uri);
                self.device_code = Some(dc);
            }
            Outcome::SignedIn(acc) => {
                self.device_code = None;
                let name = acc.name.clone();
                self.accounts.upsert(acc);
                if let Err(e) = self.accounts.save() {
                    self.error(format!("Couldn't save the account: {e}"));
                }
                self.info(format!("Signed in as {name}."));
            }
            Outcome::Launched { name, dir } => {
                self.running_games += 1;
                self.running.insert(dir, std::time::Instant::now());
                self.info(format!("{name} is starting."));
                if self.library.prefs.minimize_on_launch {
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
            Outcome::GameExited { name, dir, code, log } => {
                self.running_games = self.running_games.saturating_sub(1);
                if let Some(start) = self.running.remove(&dir) {
                    if let Some(inst) = self.instances.iter_mut().find(|i| i.dir == dir) {
                        inst.meta.play_time_secs += start.elapsed().as_secs();
                        let _ = inst.save();
                    }
                }
                if code.is_some_and(|c| c != 0) {
                    self.notices.push(Notice {
                        text: format!(
                            "{name} closed with an error (code {}). The log may say why:",
                            code.unwrap_or(-1)
                        ),
                        error: true,
                        links: vec![("Open launch log".into(), log.to_string_lossy().into_owned())],
                    });
                }
            }
            Outcome::Categories(c) => self.categories = c,
            Outcome::JavaFound { found, for_major } => {
                self.java_busy = false;
                if let Some(m) = for_major {
                    match found.iter().find(|j| j.major == m) {
                        Some(j) => {
                            self.library.prefs.java_paths.insert(m, j.path.clone());
                            self.java_edit.insert(m, j.path.to_string_lossy().into_owned());
                            self.save_library();
                        }
                        None => {
                            self.error(format!("No Java {m} found on this PC. Use Install recommended to get one."))
                        }
                    }
                }
                self.java_found = found;
            }
            Outcome::JavaInstalled { major, path } => {
                self.java_busy = false;
                self.java_edit.insert(major, path.to_string_lossy().into_owned());
                self.library.prefs.java_paths.insert(major, path);
                self.save_library();
                self.info(format!("Java {major} installed."));
            }
            Outcome::ModrinthProfiles(p) => {
                let known: HashSet<PathBuf> = self
                    .library
                    .instance_dirs
                    .iter()
                    .chain(self.library.imported_from.keys())
                    .cloned()
                    .collect();
                self.mr_profiles = Some(
                    p.into_iter()
                        .map(|p| {
                            let new = !known.contains(&p.dir);
                            (p, new)
                        })
                        .collect(),
                );
            }
            Outcome::Sizes(a, b) => self.sizes = Some((a, b)),
            Outcome::Info(s) => self.info(s),
            Outcome::Nothing => {}
            Outcome::Error(s) => {
                if self.device_code.is_some() && s.contains("sign") {
                    self.device_code = None;
                }
                self.error(s)
            }
        }
    }

    fn play(&mut self, ctx: &egui::Context, idx: usize) {
        let client_id = self.library.client_id();
        let Some(acc) = self.accounts.active().cloned() else {
            // Go straight to the Microsoft sign-in window.
            self.settings_open = true;
            self.settings_tab = SettingsTab::Account;
            self.start_sign_in(ctx, false);
            return;
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).ok();
        self.instances[idx].meta.last_played = now;
        let _ = self.instances[idx].save();
        let inst = self.instances[idx].clone();
        let memory = self.library.default_memory_mb.unwrap_or(4096);
        let prefs = self.library.prefs.clone();
        self.jobs.spawn(ctx, &format!("Preparing {}…", inst.meta.name), move |r| {
            let acc = match auth::refresh_if_needed(&client_id, &acc) {
                Ok(a) => a,
                Err(e) => return Outcome::Error(e.to_string()),
            };
            let mut accounts = Accounts::load();
            accounts.upsert(acc.clone());
            let _ = accounts.save();
            let opts = launcher::LaunchOptions {
                root: GameRoot::new(paths::game_root_dir()),
                account: acc,
                default_memory_mb: memory,
                java_overrides: prefs.java_paths.clone(),
                default_java_args: prefs.default_java_args.clone(),
                window: prefs.window_width.zip(prefs.window_height),
                fullscreen: prefs.fullscreen,
            };
            let progress = |s: String| r.progress(s);
            match launcher::launch(&inst, &opts, &progress) {
                Ok(mut child) => {
                    let later = r.later();
                    let name = inst.meta.name.clone();
                    let dir = inst.dir.clone();
                    let log = inst.dir.join("logs").join("uniloader-launch.log");
                    std::thread::spawn(move || {
                        let code = child.wait().ok().and_then(|s| s.code());
                        later.send(Outcome::GameExited { name, dir, code, log });
                    });
                    Outcome::Launched { name: inst.meta.name.clone(), dir: inst.dir.clone() }
                }
                Err(e) => Outcome::Error(format!("Couldn't start {}: {e}", inst.meta.name)),
            }
        });
    }

    /// Game version and loader the search is filtered to: the target
    /// instance's when "only compatible" is on, otherwise the sidebar's.
    fn browse_filters(&self) -> (Option<String>, Option<LoaderKind>) {
        let b = &self.browse;
        let inst = self.selected_instance().filter(|_| b.match_instance && b.kind != Kind::Modpack);
        match inst {
            Some(i) => (
                Some(i.meta.minecraft_version.clone()),
                Some(i.meta.loader.kind).filter(|k| *k != LoaderKind::Vanilla && b.kind.uses_loader()),
            ),
            None => (b.game_version.clone(), b.loader.filter(|_| b.kind.uses_loader())),
        }
    }

    fn run_search(&mut self, ctx: &egui::Context, keep_page: bool) {
        if !keep_page {
            self.browse.page = 0;
        }
        let (game_version, loader) = self.browse_filters();
        let b = &self.browse;
        let q = Query {
            text: b.text.trim().to_string(),
            kind: Some(b.kind),
            game_version,
            loader,
            page: b.page,
            page_size: b.page_size,
            // Without a key the sidebar already says CurseForge is skipped;
            // don't raise an error on every search.
            curseforge: b.curseforge && self.cf_key().is_some(),
            modrinth: b.modrinth,
            sort: b.sort,
            categories: b.categories.iter().cloned().collect(),
            client_side: b.client_side,
            server_side: b.server_side,
            open_source: b.open_source,
        };
        self.browse.results_kind = self.browse.kind;
        self.browse.searched = true;
        let key = self.cf_key();
        self.jobs.spawn(ctx, "Searching…", move |_| Outcome::Search {
            result: catalog::search(&q, key.as_deref()),
            append: false,
        });
    }

    fn install_hit(&mut self, ctx: &egui::Context, hit: Hit, kind: Kind) {
        let key = self.cf_key();
        if kind == Kind::Modpack {
            let root = self.instances_root.clone();
            self.jobs.spawn(ctx, &format!("Installing {}…", hit.title), move |r| {
                match catalog::install_modpack(&hit, &root, key.as_deref(), |s| r.progress(s)) {
                    Ok((mut inst, report)) => {
                        catalog::fetch_metadata(&mut inst, key.as_deref());
                        Outcome::Instance { note: Some(format!("Installed modpack {}.", inst.meta.name)), inst, report }
                    }
                    Err(e) => Outcome::Error(format!("Couldn't install {}: {e}", hit.title)),
                }
            });
            return;
        }
        let Some(mut inst) = self.selected_instance().cloned() else {
            self.error("Create or import an instance first, then install into it.");
            return;
        };
        if kind != Kind::Mod {
            self.jobs.spawn(ctx, &format!("Installing {}…", hit.title), move |_| {
                match catalog::install_content(&inst, &hit, kind, key.as_deref()) {
                    Ok(report) => Outcome::Instance {
                        note: (!report.installed.is_empty()).then(|| {
                            format!("Installed {} into {}'s {} folder.", hit.title, inst.meta.name, kind.folder())
                        }),
                        inst,
                        report,
                    },
                    Err(e) => Outcome::Error(format!("Couldn't install {}: {e}", hit.title)),
                }
            });
            return;
        }
        self.jobs.spawn(ctx, &format!("Installing {}…", hit.title), move |_| {
            match catalog::install_mod(&mut inst, &hit, key.as_deref()) {
                Ok(report) => Outcome::Instance {
                    note: if !report.installed.is_empty() {
                        Some(format!("Installed {} into {}.", report.installed.join(", "), inst.meta.name))
                    } else if report.manual.is_empty() {
                        Some(format!("{} is already installed in {}.", hit.title, inst.meta.name))
                    } else {
                        None
                    },
                    inst,
                    report,
                },
                Err(e) => Outcome::Error(format!("Couldn't install {}: {e}", hit.title)),
            }
        });
    }

    /// Download threads and reuse of other launchers' files, from Settings.
    /// Get new instances ready to play in the background (Java, loader,
    /// libraries, assets), so the first Play starts right away.
    fn prewarm(&mut self, insts: Vec<Instance>) {
        if insts.is_empty() {
            return;
        }
        let overrides = self.library.prefs.java_paths.clone();
        self.jobs.spawn_quiet(&self.ctx, move |_| {
            let root = GameRoot::new(paths::game_root_dir());
            for inst in &insts {
                // Failures are fine here: Play does the same work and reports errors.
                let _ = launcher::prepare(inst, &root, &overrides, &|_| {});
            }
            Outcome::Nothing
        });
    }

    fn apply_download_prefs(&self) {
        use uniloader_core::launch::download;
        let p = &self.library.prefs;
        download::set_concurrency(p.max_concurrent_downloads as usize);
        let mut mirrors = Vec::new();
        if p.reuse_other_launchers {
            mirrors.extend(app_import::meta_dir());
            if let Some(appdata) = dirs_appdata() {
                mirrors.push(appdata.join(".minecraft"));
            }
            mirrors.extend(paths::curseforge_install_dirs());
        }
        download::set_mirrors(paths::game_root_dir(), mirrors);
    }

    fn import_modrinth(&mut self, ctx: &egui::Context, profiles: Vec<AppProfile>) {
        let key = self.cf_key();
        self.jobs.spawn(ctx, "Importing Modrinth App instances…", move |r| {
            let mut ok = Vec::new();
            let mut errors = Vec::new();
            for (i, p) in profiles.iter().enumerate() {
                r.progress(format!("Importing {} ({}/{})", p.name, i + 1, profiles.len()));
                let copied = copy_with_progress(r, &p.dir, &p.name).and_then(|copy| {
                    let mut p2 = p.clone();
                    // Keep the icon with the instance, not in Modrinth's cache.
                    if let Some(icon) = p.icon.as_ref().filter(|i| i.is_file()) {
                        let ext = icon.extension().and_then(|e| e.to_str()).unwrap_or("png");
                        let to = copy.join(format!("icon.{ext}"));
                        if std::fs::copy(icon, &to).is_ok() {
                            p2.icon = Some(to);
                        }
                    }
                    p2.dir = copy.clone();
                    app_import::adopt(&p2).map_err(|e| e.to_string()).map(|inst| (copy, inst))
                });
                match copied {
                    Ok((copy, mut inst)) => {
                        // Link the jars to Modrinth/CurseForge so they get names, icons and updates.
                        let _ = catalog::identify_local_mods(&mut inst, key.as_deref());
                        catalog::fetch_metadata(&mut inst, key.as_deref());
                        ok.push((p.dir.clone(), copy));
                    }
                    Err(e) => errors.push(format!("Couldn't import {}: {e}", p.name)),
                }
            }
            Outcome::Adopted { dirs: ok, errors }
        });
    }

    fn scan_modrinth(&mut self, ctx: &egui::Context) {
        self.mr_profiles = Some(Vec::new());
        self.jobs.spawn_quiet(ctx, |_| match app_import::app_dir() {
            Some(dir) => match app_import::list_profiles(&dir) {
                Ok(p) => Outcome::ModrinthProfiles(p),
                Err(e) => Outcome::Error(e.to_string()),
            },
            None => Outcome::ModrinthProfiles(Vec::new()),
        });
    }

    fn open_cf_import(&mut self, root: Option<PathBuf>) {
        let root = root.or_else(|| paths::find_curseforge_instance_dirs().into_iter().next());
        let Some(root) = root else {
            self.cf_import = Some(CfImport { found: vec![], root: PathBuf::new() });
            return;
        };
        let found = instance_import::scan_instances_root(&root)
            .into_iter()
            .map(|d| {
                let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let already = self.library.imported_from.contains_key(&d);
                (d, name, !already)
            })
            .collect();
        self.cf_import = Some(CfImport { found, root });
    }

    fn import_pack_file(&mut self, ctx: &egui::Context) {
        let Some(file) = crate::dialogs::pick_pack() else {
            return;
        };
        let root = self.instances_root.clone();
        let key = self.cf_key();
        self.jobs.spawn(ctx, "Importing pack…", move |r| {
            let is_mrpack = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("mrpack"));
            let result = if is_mrpack {
                (|| {
                    let name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let imp = modrinth::mrpack::import_mrpack(&file, &catalog::unique_dir(&root, &name))?;
                    modrinth::mrpack::fetch_pending(&imp.pending, |i, n| {
                        r.progress(format!("Downloading files {i}/{n}"))
                    })?;
                    let mut inst = imp.instance;
                    inst.sync_mods_folder()?;
                    let _ = catalog::identify_local_mods(&mut inst, key.as_deref());
                    inst.save()?;
                    Ok((inst, Default::default()))
                })()
            } else {
                (|| {
                    let m = manifest::read_manifest(&file)?;
                    let imp = manifest::import_pack(&file, &catalog::unique_dir(&root, &m.name))?;
                    let mut inst = imp.instance;
                    let report =
                        catalog::fetch_curseforge_pack_files(&mut inst, &imp.pending, key.as_deref(), |i, n| {
                            r.progress(format!("Downloading mods {i}/{n}"))
                        })?;
                    Ok::<_, uniloader_core::Error>((inst, report))
                })()
            };
            match result {
                Ok((mut inst, report)) => {
                    catalog::fetch_metadata(&mut inst, key.as_deref());
                    Outcome::Instance { note: Some(format!("Imported {}.", inst.meta.name)), inst, report }
                }
                Err(e) => Outcome::Error(format!("Couldn't import {}: {e}", file.display())),
            }
        });
    }

    fn maybe_fetch_metadata(&mut self, ctx: &egui::Context, idx: usize) {
        let inst = &self.instances[idx];
        if self.metadata_fetched.contains(&inst.dir) {
            return;
        }
        let missing = inst.meta.mods.iter().any(|m| m.icon_url.is_none())
            || (inst.meta.icon_url.as_deref().is_none_or(str::is_empty)
                && matches!(inst.meta.origin, Origin::CurseForgePack { .. } | Origin::CurseForgeInstance { .. }));
        self.metadata_fetched.insert(inst.dir.clone());
        if !missing {
            return;
        }
        let mut inst = inst.clone();
        let key = self.cf_key();
        self.jobs.spawn_quiet(ctx, move |_| {
            catalog::fetch_metadata(&mut inst, key.as_deref());
            Outcome::Refreshed(inst)
        });
    }

    // ------------------------------------------------------------------ ui

    fn recent_instances(&self, n: usize) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.instances.len()).collect();
        idx.sort_by_key(|&i| std::cmp::Reverse(self.instances[i].meta.last_played.unwrap_or(0)));
        idx.truncate(n);
        idx
    }

    fn ui_nav(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.add_space(12.0);
            // Logo mark.
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), egui::Sense::hover());
            match self.logo_texture(&ctx) {
                Some(tex) => {
                    egui::Image::new(&tex).paint_at(ui, rect);
                }
                None => t::brand_rect(ui, rect.shrink(3.0), CornerRadius::same(12), false),
            }
            ui.add_space(10.0);
            if t::nav_button(ui, Glyph::Home, self.view == View::Home, "Home").clicked() {
                self.view = View::Home;
            }
            let lib = matches!(self.view, View::Library | View::Instance);
            if t::nav_button(ui, Glyph::Library, lib, "Library").clicked() {
                self.view = View::Library;
            }
            if t::nav_button(ui, Glyph::Compass, self.view == View::Browse, "Discover content").clicked() {
                self.view = View::Browse;
            }
            if t::nav_button(ui, Glyph::Plus, false, "Create an instance").clicked() {
                self.open_new_instance(&ctx);
            }
            let recent = self.recent_instances(3);
            if !recent.is_empty() {
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(28.0, 1.0), egui::Sense::hover());
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, t::DIVIDER()));
                ui.add_space(4.0);
                for i in recent {
                    let inst = &self.instances[i];
                    let icon = self.icons.get(inst.meta.icon_url.as_deref());
                    let r = t::tile(ui, 40.0, &inst.meta.name, icon.as_ref())
                        .interact(egui::Sense::click())
                        .on_hover_text(&inst.meta.name)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() {
                        self.open_instance(i);
                    }
                }
            }
            let bottom = ui.available_height() - 112.0;
            if bottom > 0.0 {
                ui.add_space(bottom);
            }
            if t::nav_button(ui, Glyph::Gear, self.settings_open, "Settings").clicked() {
                self.settings_open = true;
            }
            let who = self.accounts.active().map(|a| a.name.clone());
            let tip = who.as_ref().map(|n| format!("Signed in as {n}")).unwrap_or_else(|| "Sign in".into());
            let r = match &who {
                Some(name) => t::tile(ui, 36.0, name, None)
                    .interact(egui::Sense::click())
                    .on_hover_text(tip)
                    .on_hover_cursor(egui::CursorIcon::PointingHand),
                None => t::nav_button(ui, Glyph::User, false, &tip),
            };
            let many = self.accounts.accounts.len() > 1;
            if r.clicked() && !many {
                self.settings_open = true;
                self.settings_tab = SettingsTab::Account;
            }
            if many {
                let names: Vec<(String, String)> =
                    self.accounts.accounts.iter().map(|a| (a.name.clone(), a.uuid.clone())).collect();
                egui::Popup::menu(&r).align(egui::RectAlign::RIGHT_END).show(|ui| {
                    ui.label(RichText::new("Play as").color(t::FAINT()).size(12.0));
                    for (name, uuid) in names {
                        let on = self.accounts.active.as_deref() == Some(uuid.as_str());
                        if ui.selectable_label(on, name).clicked() {
                            self.accounts.active = Some(uuid);
                            let _ = self.accounts.save();
                        }
                    }
                    ui.separator();
                    if ui.button("Manage accounts…").clicked() {
                        self.settings_open = true;
                        self.settings_tab = SettingsTab::Account;
                    }
                });
            }
        });
    }

    fn ui_topbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let crumb = |ui: &mut egui::Ui, text: &str, link: bool| {
                let rt = RichText::new(text).font(t::bold_font(14.0)).color(if link {
                    t::SECONDARY()
                } else {
                    t::HEADING()
                });
                ui.add(egui::Label::new(rt).sense(if link { egui::Sense::click() } else { egui::Sense::hover() }))
                    .on_hover_cursor(if link { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default })
                    .clicked()
            };
            match self.view {
                View::Home => {
                    crumb(ui, "Home", false);
                }
                View::Library => {
                    crumb(ui, "Library", false);
                }
                View::Instance => {
                    if crumb(ui, "Library", true) {
                        self.view = View::Library;
                    }
                    ui.label(RichText::new("›").color(t::FAINT()));
                    let name = self.selected_instance().map(|i| i.meta.name.clone()).unwrap_or_default();
                    crumb(ui, &name, false);
                }
                View::Browse => {
                    crumb(ui, "Discover content", false);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dot = |ui: &mut egui::Ui, color: Color32| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, color);
                };
                if let Some(s) = &self.jobs.status {
                    ui.label(RichText::new(s).color(t::TEXT()));
                    ui.spinner();
                } else if self.running_games > 0 {
                    let n = self.running_games;
                    let text = format!("{n} instance{} running", if n == 1 { "" } else { "s" });
                    ui.label(RichText::new(text).color(t::HEADING()));
                    dot(ui, t::BRAND());
                } else {
                    ui.label(RichText::new("No instances running").color(t::SECONDARY()));
                    dot(ui, t::FAINT());
                }
            });
        });
    }

    fn ui_notices(&mut self, ui: &mut egui::Ui) {
        if self.notices.is_empty() {
            return;
        }
        let mut close = None;
        for (i, n) in self.notices.iter().enumerate() {
            let bar = if n.error { t::RED() } else { t::BRAND() };
            let r = egui::Frame::new()
                .fill(t::RAISED())
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin { left: 20, right: 12, top: 10, bottom: 10 })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 30.0;
                        ui.add_sized([w, 0.0], egui::Label::new(RichText::new(&n.text).color(t::HEADING())).wrap());
                        if ui
                            .add(egui::Button::new(RichText::new("✕").color(t::SECONDARY())).frame(false))
                            .on_hover_text("Dismiss")
                            .clicked()
                        {
                            close = Some(i);
                        }
                    });
                    for (name, url) in &n.links {
                        if ui.link(name).clicked() {
                            let _ = open::that(url);
                        }
                    }
                });
            let rect = r.response.rect;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min + Vec2::new(8.0, 10.0), Vec2::new(4.0, rect.height() - 20.0)),
                CornerRadius::same(2),
                bar,
            );
            ui.add_space(4.0);
        }
        if let Some(i) = close {
            self.notices.remove(i);
        }
        ui.add_space(8.0);
    }

    /// Scrollable page body with the standard padding.
    fn page(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin { left: 28, right: 28, top: 24, bottom: 28 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            });
        });
    }

    // ---------------------------------------------------------------- home

    fn ui_home(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.home_requested {
            self.home_requested = true;
            let key = self.cf_key();
            self.jobs.spawn_quiet(&ctx, move |_| {
                let q = Query {
                    text: String::new(),
                    kind: Some(Kind::Modpack),
                    page_size: 9,
                    curseforge: key.is_some(),
                    modrinth: true,
                    ..Default::default()
                };
                Outcome::HomePacks(catalog::search(&q, key.as_deref()).hits)
            });
        }
        let busy = self.jobs.busy();
        let mut play = None;
        let mut open = None;
        let mut install = None;
        let mut import_cf = false;
        let mut new_inst = false;
        Self::page(ui, |ui| {
            self.ui_notices(ui);
            ui.label(t::heading("Welcome back!", 30.0));
            ui.add_space(14.0);
            if self.instances.is_empty() {
                t::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(t::bold("Get started", 18.0));
                    ui.label(
                        "Bring in your CurseForge instances, or create a new one. UniLoader copies them, so the originals stay untouched.",
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if t::primary(ui, "Import from CurseForge", 38.0, true).clicked() {
                            import_cf = true;
                        }
                        if t::secondary(ui, "Create an instance", true).clicked() {
                            new_inst = true;
                        }
                    });
                });
            } else {
                ui.label(t::bold("Jump back in", 20.0));
                ui.add_space(4.0);
                for i in self.recent_instances(4) {
                    let inst = &self.instances[i];
                    let icon = self.icons.get(inst.meta.icon_url.as_deref());
                    let w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 72.0), egui::Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(16),
                        if resp.hovered() { t::BUTTON() } else { t::RAISED() },
                    );
                    let tile = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 12.0), Vec2::splat(48.0));
                    t::paint_tile(ui, tile, &inst.meta.name, icon.as_ref());
                    let x = tile.right() + 14.0;
                    let text_w = w - 220.0;
                    paint_line(
                        ui,
                        egui::pos2(x, rect.top() + 15.0),
                        &inst.meta.name,
                        t::bold_font(16.0),
                        t::HEADING(),
                        text_w,
                    );
                    let sub = format!(
                        "{}  ·  {}",
                        instance_kind(inst),
                        played_text(inst.meta.last_played)
                            .map(|p| format!("Played {p}"))
                            .unwrap_or_else(|| "Never played".into())
                    );
                    paint_line(
                        ui,
                        egui::pos2(x, rect.top() + 40.0),
                        &sub,
                        egui::FontId::proportional(13.0),
                        t::SECONDARY(),
                        text_w,
                    );
                    let btn = egui::Rect::from_min_size(
                        egui::pos2(rect.right() - 104.0, rect.center().y - 18.0),
                        Vec2::new(92.0, 36.0),
                    );
                    let pr = place(ui, btn, |ui: &mut egui::Ui| t::play_button(ui, 36.0, "Play", !busy));
                    if pr.clicked() {
                        play = Some(i);
                    } else if resp.clicked() {
                        open = Some(i);
                    }
                    ui.add_space(0.0);
                }
            }

            ui.add_space(22.0);
            ui.label(t::bold("Discover a modpack", 20.0));
            ui.add_space(4.0);
            if self.home_packs.is_empty() {
                ui.label(RichText::new("Loading popular modpacks…").color(t::SECONDARY()));
            }
            let gap = 12.0;
            let cols = ((ui.available_width() + gap) / (300.0 + gap)).floor().clamp(1.0, 3.0) as usize;
            let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
            for (r, row) in self.home_packs.chunks(cols).enumerate() {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (c, h) in row.iter().enumerate() {
                        let icon = self.icons.get(h.icon_url.as_deref());
                        ui.allocate_ui(Vec2::new(w, 170.0), |ui| {
                            t::card(ui, |ui| {
                                ui.set_width(w - 32.0);
                                ui.set_height(138.0);
                                ui.horizontal(|ui| {
                                    t::tile(ui, 64.0, &h.title, icon.as_ref());
                                    ui.add_space(4.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.add(egui::Label::new(t::bold(&h.title, 16.0)).truncate());
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("by {}", h.author)).color(t::SECONDARY()),
                                            )
                                            .truncate(),
                                        );
                                        source_tag(ui, h.source);
                                    });
                                });
                                summary(ui, &h.summary, 2);
                                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                                    ui.horizontal(|ui| {
                                        downloads(ui, h.downloads);
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if t::primary(ui, "Install", 32.0, !busy).clicked() {
                                                install = Some(r * cols + c);
                                            }
                                        });
                                    });
                                });
                            });
                        });
                    }
                });
                ui.add_space(gap);
            }
        });
        if import_cf {
            self.open_cf_import(None);
        }
        if new_inst {
            self.open_new_instance(&ctx);
        }
        if let Some(i) = play {
            self.play(&ctx, i);
        } else if let Some(i) = open {
            self.open_instance(i);
        }
        if let Some(i) = install {
            let hit = self.home_packs[i].clone();
            self.install_hit(&ctx, hit, Kind::Modpack);
        }
    }

    // ------------------------------------------------------------- library

    fn ui_library(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut import_cf = false;
        let mut import_mr = false;
        let mut import_file = false;
        let mut new_inst = false;
        let busy = self.jobs.busy();
        let mut play = None;
        let mut open = None;
        let show_time = self.library.prefs.show_play_time;
        Self::page(ui, |ui| {
            self.ui_notices(ui);
            ui.horizontal(|ui| {
                ui.label(t::heading("Library", 30.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if t::glyph_button(ui, Glyph::Plus, "Create instance", true, true).clicked() {
                        new_inst = true;
                    }
                    let imp = t::glyph_button(ui, Glyph::Download, "Import", false, true);
                    egui::Popup::menu(&imp).show(|ui| {
                        ui.set_min_width(250.0);
                        if ui.button("CurseForge instances…").clicked() {
                            import_cf = true;
                        }
                        if ui.button("Modrinth App instances…").clicked() {
                            import_mr = true;
                        }
                        if ui.button("Modpack file (.zip / .mrpack)…").clicked() {
                            import_file = true;
                        }
                    });
                });
            });
            ui.add_space(12.0);
            let all = self.instances.len();
            let packs = self.instances.iter().filter(|i| is_downloaded(i)).count();
            t::tabs(
                ui,
                &mut self.lib_tab,
                &[
                    (LibTab::All, format!("All instances  {all}")),
                    (LibTab::Downloaded, format!("Modpacks  {packs}")),
                    (LibTab::Custom, format!("Custom  {}", all - packs)),
                ],
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 2.0 * 230.0 - 24.0).max(200.0);
                t::search_box(ui, &mut self.lib_filter, "Search", w);
                let sort = t::dropdown(ui, "Sort by", lib_sort_label(self.lib_sort), 230.0);
                egui::Popup::menu(&sort).show(|ui| {
                    ui.set_min_width(220.0);
                    for s in [LibSort::Name, LibSort::LastPlayed, LibSort::PlayTime, LibSort::GameVersion] {
                        if ui.selectable_label(self.lib_sort == s, lib_sort_label(s)).clicked() {
                            self.lib_sort = s;
                        }
                    }
                });
                let group = t::dropdown(ui, "Group by", lib_group_label(self.lib_group), 230.0);
                egui::Popup::menu(&group).show(|ui| {
                    ui.set_min_width(220.0);
                    for g in [LibGroup::None, LibGroup::Loader, LibGroup::GameVersion, LibGroup::Source] {
                        if ui.selectable_label(self.lib_group == g, lib_group_label(g)).clicked() {
                            self.lib_group = g;
                        }
                    }
                });
            });
            ui.add_space(16.0);

            if self.instances.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(t::bold("No instances yet", 20.0));
                    ui.label(
                        RichText::new("Import from CurseForge or the Modrinth App, or install a modpack.")
                            .color(t::SECONDARY()),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 420.0).max(0.0) / 2.0);
                        if t::primary(ui, "Import from CurseForge", 40.0, true).clicked() {
                            import_cf = true;
                        }
                        if t::secondary(ui, "Import from Modrinth App", true).clicked() {
                            import_mr = true;
                        }
                    });
                });
                return;
            }

            let filter = self.lib_filter.to_lowercase();
            let tab = self.lib_tab;
            let mut items: Vec<usize> = (0..self.instances.len())
                .filter(|&i| {
                    let inst = &self.instances[i];
                    let tab_ok = match tab {
                        LibTab::All => true,
                        LibTab::Downloaded => is_downloaded(inst),
                        LibTab::Custom => !is_downloaded(inst),
                    };
                    tab_ok && (filter.is_empty() || inst.meta.name.to_lowercase().contains(&filter))
                })
                .collect();
            let insts = &self.instances;
            items.sort_by(|&a, &b| {
                let (a, b) = (&insts[a].meta, &insts[b].meta);
                match self.lib_sort {
                    LibSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    LibSort::LastPlayed => b.last_played.cmp(&a.last_played),
                    LibSort::PlayTime => b.play_time_secs.cmp(&a.play_time_secs),
                    LibSort::GameVersion => version_key(&b.minecraft_version).cmp(&version_key(&a.minecraft_version)),
                }
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            // Groups keep the sorted order inside them.
            let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
            for i in items {
                let key = lib_group_key(&self.instances[i], self.lib_group);
                match groups.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, v)) => v.push(i),
                    None => groups.push((key, vec![i])),
                }
            }
            if self.lib_group == LibGroup::GameVersion {
                groups.sort_by_key(|g| std::cmp::Reverse(version_key(&g.0)));
            } else {
                groups.sort_by(|a, b| a.0.cmp(&b.0));
            }

            let gap = 12.0;
            let cols = ((ui.available_width() + gap) / (300.0 + gap)).floor().max(1.0) as usize;
            let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
            for (key, members) in &groups {
                if self.lib_group != LibGroup::None {
                    ui.horizontal(|ui| {
                        ui.label(t::bold(key, 17.0));
                        ui.label(RichText::new(members.len().to_string()).color(t::FAINT()));
                    });
                    ui.add_space(8.0);
                }
                for row in members.chunks(cols) {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &i in row {
                            match self.library_card(ui, i, w, busy, show_time) {
                                CardClick::Play => play = Some(i),
                                CardClick::Open => open = Some(i),
                                CardClick::None => {}
                            }
                        }
                    });
                    ui.add_space(gap);
                }
                if self.lib_group != LibGroup::None {
                    ui.add_space(10.0);
                }
            }
        });
        if import_cf {
            self.open_cf_import(None);
        }
        if import_mr {
            self.settings_open = true;
            self.settings_tab = SettingsTab::Import;
            self.scan_modrinth(&ctx);
        }
        if import_file {
            self.import_pack_file(&ctx);
        }
        if new_inst {
            self.open_new_instance(&ctx);
        }
        if let Some(i) = play {
            self.play(&ctx, i);
        } else if let Some(i) = open {
            self.open_instance(i);
        }
    }

    /// An instance card: icon, name, "loader version" with a gamepad, and play time.
    fn library_card(&mut self, ui: &mut egui::Ui, i: usize, w: f32, busy: bool, show_time: bool) -> CardClick {
        let inst = &self.instances[i];
        let icon = self.icons.get(inst.meta.icon_url.as_deref());
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 88.0), egui::Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let hovered = resp.hovered();
        ui.painter().rect_filled(rect, CornerRadius::same(16), if hovered { t::BUTTON() } else { t::RAISED() });
        let tile = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 12.0), Vec2::splat(64.0));
        t::paint_tile(ui, tile, &inst.meta.name, icon.as_ref());
        let x = tile.right() + 14.0;
        let text_w = rect.right() - x - if hovered { 60.0 } else { 14.0 };
        let running = self.running.contains_key(&inst.dir);
        paint_line(ui, egui::pos2(x, rect.top() + 14.0), &inst.meta.name, t::bold_font(15.0), t::HEADING(), text_w);
        let loader = format!("{} {}", inst.meta.loader.kind.label(), inst.meta.minecraft_version);
        let g = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 39.0), Vec2::splat(15.0));
        t::glyph(ui, g, Glyph::Gamepad, t::SECONDARY());
        paint_line(
            ui,
            egui::pos2(x + 21.0, rect.top() + 38.0),
            &loader,
            egui::FontId::proportional(13.0),
            t::TEXT(),
            text_w - 21.0,
        );
        let third = if running {
            Some(("Running".to_string(), t::BRAND()))
        } else if show_time && inst.meta.play_time_secs > 0 {
            Some((format!("Played {}", play_time_text(inst.meta.play_time_secs)), t::FAINT()))
        } else {
            played_text(inst.meta.last_played).map(|s| (format!("Played {s}"), t::FAINT()))
        };
        if let Some((s, c)) = third {
            let g = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 60.0), Vec2::splat(14.0));
            t::glyph(ui, g, Glyph::Clock, c);
            paint_line(
                ui,
                egui::pos2(x + 21.0, rect.top() + 59.0),
                &s,
                egui::FontId::proportional(12.0),
                c,
                text_w - 21.0,
            );
        }
        if hovered && !busy {
            let c = egui::pos2(rect.right() - 34.0, rect.center().y);
            let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.distance(c) <= 20.0);
            t::play_overlay(ui, c, 20.0, over);
            if resp.clicked() && over {
                return CardClick::Play;
            }
        }
        if resp.clicked() {
            CardClick::Open
        } else {
            CardClick::None
        }
    }

    // ------------------------------------------------------------ instance

    fn ui_instance(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(idx) = self.selected.filter(|&i| i < self.instances.len()) else {
            self.view = View::Library;
            return;
        };
        let inst = self.instances[idx].clone();
        let busy = self.jobs.busy();
        let updates: Vec<Update> =
            self.updates.as_ref().filter(|(d, _)| *d == inst.dir).map(|(_, u)| u.clone()).unwrap_or_default();

        let mut play = false;
        let mut menu_action: Option<&str> = None;
        egui::Frame::new().inner_margin(Margin { left: 28, right: 28, top: 24, bottom: 0 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.ui_notices(ui);
            ui.horizontal(|ui| {
                let icon = self.icons.get(inst.meta.icon_url.as_deref());
                t::tile(ui, 96.0, &inst.meta.name, icon.as_ref());
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add(egui::Label::new(t::heading(&inst.meta.name, 28.0)).truncate());
                    ui.label(RichText::new(instance_kind(&inst)).size(15.0).color(t::TEXT()));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let played = played_text(inst.meta.last_played)
                            .map(|p| format!("Played {p}"))
                            .unwrap_or_else(|| "Never played".into());
                        t::chip(ui, played);
                        match &inst.meta.origin {
                            Origin::CurseForgePack { version, .. } => t::badge(
                                ui,
                                format!(
                                    "CurseForge pack{}",
                                    version.as_ref().map(|v| format!(" {v}")).unwrap_or_default()
                                ),
                                t::CF_COLOR(),
                                t::CF_BG(),
                            ),
                            Origin::CurseForgeInstance { .. } => {
                                t::badge(ui, "From CurseForge", t::CF_COLOR(), t::CF_BG())
                            }
                            Origin::ModrinthPack { .. } => t::badge(ui, "Modrinth pack", t::BRAND(), t::BRAND_BG()),
                            Origin::Created => {}
                        }
                        if let Some(m) = inst.meta.memory_mb {
                            t::chip(ui, format!("{:.0} GB RAM", m as f32 / 1024.0));
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more = t::icon_button(ui, Glyph::Dots, 44.0, "More actions");
                    egui::Popup::menu(&more).show(|ui| {
                        ui.set_min_width(230.0);
                        if ui.button("Open folder").clicked() {
                            menu_action = Some("folder");
                        }
                        if ui.button("Export as CurseForge zip…").clicked() {
                            menu_action = Some("export");
                        }
                        if ui.button("Identify unknown mods").clicked() {
                            menu_action = Some("identify");
                        }
                        if ui.button("Check for updates").clicked() {
                            menu_action = Some("updates");
                        }
                        ui.separator();
                        let remove = ui
                            .button(RichText::new("Remove from library").color(t::RED()))
                            .on_hover_text("Files on disk are not deleted.");
                        if remove.clicked() {
                            menu_action = Some("forget");
                        }
                    });
                    if t::icon_button(ui, Glyph::Gear, 44.0, "Instance settings").clicked() {
                        self.inst_tab = InstTab::Settings;
                    }
                    if t::play_button(ui, 44.0, "Play", !busy).clicked() {
                        play = true;
                    }
                });
            });
            ui.add_space(18.0);
            let mods_label = format!("Content  {}", inst.meta.mods.len());
            t::tabs(ui, &mut self.inst_tab, &[(InstTab::Mods, mods_label), (InstTab::Settings, "Settings".into())]);
            ui.add_space(14.0);
        });

        if play {
            self.play(&ctx, idx);
        }
        match menu_action {
            Some("folder") => {
                let _ = open::that(&inst.dir);
            }
            Some("export") => {
                if let Some(out) = crate::dialogs::save_zip(&inst.meta.name) {
                    let i2 = inst.clone();
                    self.jobs.spawn(&ctx, "Exporting…", move |_| {
                        match manifest::export_pack(&i2, &out, &manifest::ExportOptions::default()) {
                            Ok(m) => Outcome::Info(format!(
                                "Exported {} to {} ({} CurseForge mods referenced, the rest bundled).",
                                i2.meta.name,
                                out.display(),
                                m.files.len()
                            )),
                            Err(e) => Outcome::Error(format!("Export failed: {e}")),
                        }
                    });
                }
            }
            Some("identify") => self.identify(&ctx, &inst),
            Some("updates") => self.check_updates(&ctx, &inst),
            Some("forget") => {
                self.library.forget(&inst.dir);
                self.save_library();
                self.reload();
                self.view = View::Library;
                return;
            }
            _ => {}
        }

        match self.inst_tab {
            InstTab::Mods => self.ui_mods(ui, idx, &inst, &updates, busy),
            InstTab::Settings => self.ui_instance_settings(ui, idx),
        }
    }

    fn identify(&mut self, ctx: &egui::Context, inst: &Instance) {
        let key = self.cf_key();
        let mut i2 = inst.clone();
        let locals = inst.meta.mods.iter().filter(|m| m.source == ModSource::Local).count();
        self.jobs.spawn(ctx, "Identifying mods…", move |_| {
            match catalog::identify_local_mods(&mut i2, key.as_deref()) {
                Ok(n) => {
                    catalog::fetch_metadata(&mut i2, key.as_deref());
                    Outcome::Instance {
                        note: Some(format!("Identified {n} of {locals} unknown mod(s).")),
                        inst: i2,
                        report: Default::default(),
                    }
                }
                Err(e) => Outcome::Error(format!("Couldn't identify mods: {e}")),
            }
        });
    }

    fn check_updates(&mut self, ctx: &egui::Context, inst: &Instance) {
        let key = self.cf_key();
        let i2 = inst.clone();
        self.jobs.spawn(ctx, "Checking for updates…", move |_| match catalog::check_updates(&i2, key.as_deref()) {
            Ok(updates) => Outcome::Updates { dir: i2.dir.clone(), updates },
            Err(e) => Outcome::Error(format!("Update check failed: {e}")),
        });
    }

    fn update_mods(&mut self, ctx: &egui::Context, inst: &Instance, ups: Vec<Update>) {
        let mut i2 = inst.clone();
        if let Some((_, list)) = &mut self.updates {
            list.retain(|u| !ups.iter().any(|x| x.file_name == u.file_name));
        }
        self.jobs.spawn(ctx, "Updating mods…", move |r| {
            let mut errs = Vec::new();
            for (n, u) in ups.iter().enumerate() {
                r.progress(format!("Updating {} ({}/{})", u.title, n + 1, ups.len()));
                if let Err(e) = catalog::apply_update(&mut i2, u) {
                    errs.push(e.to_string());
                }
            }
            let note = if errs.is_empty() {
                format!("Updated {} mod(s).", ups.len())
            } else {
                format!("Updated {} of {} mod(s). Problems: {}", ups.len() - errs.len(), ups.len(), errs.join("; "))
            };
            Outcome::Instance { inst: i2, report: Default::default(), note: Some(note) }
        });
    }

    fn ui_mods(&mut self, ui: &mut egui::Ui, idx: usize, inst: &Instance, updates: &[Update], busy: bool) {
        let ctx = ui.ctx().clone();
        let disabled = inst.meta.mods.iter().filter(|m| !m.enabled).count();
        let unknown = inst.meta.mods.iter().filter(|m| m.source == ModSource::Local).count();
        let mut update_one: Option<Update> = None;
        let mut update_all = false;
        egui::Frame::new().inner_margin(Margin { left: 28, right: 28, top: 0, bottom: 12 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                t::search_box(ui, &mut self.mod_filter, &format!("Search {} projects…", inst.meta.mods.len()), 300.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if t::primary(ui, "+ Add content", 38.0, true).clicked() {
                        self.view = View::Browse;
                        self.browse.kind = Kind::Mod;
                        self.browse.match_instance = true;
                        self.browse.searched = false;
                    }
                    if !updates.is_empty() {
                        let label = format!("Update all ({})", updates.len());
                        if t::tinted(ui, &label, t::BRAND(), t::BRAND_BG(), !busy).clicked() {
                            update_all = true;
                        }
                    } else if t::secondary(ui, "Check for updates", !busy).clicked() {
                        self.check_updates(&ctx, inst);
                    }
                    if unknown > 0
                        && t::secondary(ui, "Identify unknown", !busy)
                            .on_hover_text("Look these jars up on Modrinth and CurseForge so they can be updated")
                            .clicked()
                    {
                        self.identify(&ctx, inst);
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut pill = |ui: &mut egui::Ui, f: ModFilter, label: String| {
                    if t::pill(ui, &label, self.mod_view == f) {
                        self.mod_view = f;
                    }
                };
                pill(ui, ModFilter::All, "All".into());
                if !updates.is_empty() {
                    pill(ui, ModFilter::Updates, format!("Updates available  {}", updates.len()));
                }
                if disabled > 0 {
                    pill(ui, ModFilter::Disabled, format!("Disabled  {disabled}"));
                }
                if unknown > 0 {
                    pill(ui, ModFilter::Unknown, format!("Unknown source  {unknown}"));
                }
            });
        });

        let filter = self.mod_filter.to_lowercase();
        let view = self.mod_view;
        let rows: Vec<usize> = (0..inst.meta.mods.len())
            .filter(|&i| {
                let m = &inst.meta.mods[i];
                let text_ok = filter.is_empty()
                    || m.title().to_lowercase().contains(&filter)
                    || m.file_name.to_lowercase().contains(&filter);
                let view_ok = match view {
                    ModFilter::All => true,
                    ModFilter::Updates => updates.iter().any(|u| u.file_name == m.file_name),
                    ModFilter::Disabled => !m.enabled,
                    ModFilter::Unknown => m.source == ModSource::Local,
                };
                text_ok && view_ok
            })
            .collect();

        let mut toggle: Option<(String, bool)> = None;
        let row_h = 68.0;
        egui::Frame::new().inner_margin(Margin { left: 28, right: 28, top: 0, bottom: 20 }).show(ui, |ui| {
            if inst.meta.mods.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(t::bold("No content yet", 18.0));
                    ui.label(
                        RichText::new("Use Add content to find mods on Modrinth and CurseForge.").color(t::SECONDARY()),
                    );
                });
                return;
            }
            egui::Frame::new().fill(t::RAISED()).corner_radius(CornerRadius::same(16)).show(ui, |ui| {
                // Column header.
                let w = ui.available_width();
                let file_col = (w * 0.3).clamp(160.0, 360.0);
                let actions_w = 190.0;
                let (hr, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), egui::Sense::hover());
                let hf = t::bold_font(13.0);
                ui.painter().text(
                    egui::pos2(hr.left() + 20.0, hr.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Name",
                    hf.clone(),
                    t::SECONDARY(),
                );
                ui.painter().text(
                    egui::pos2(hr.right() - actions_w - file_col, hr.center().y),
                    egui::Align2::LEFT_CENTER,
                    "File",
                    hf.clone(),
                    t::SECONDARY(),
                );
                ui.painter().text(
                    egui::pos2(hr.right() - 20.0, hr.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "Actions",
                    hf,
                    t::SECONDARY(),
                );
                ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0, t::DIVIDER()));
                if rows.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("Nothing matches.").color(t::SECONDARY())));
                    ui.add_space(20.0);
                    return;
                }
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                    ui,
                    row_h,
                    rows.len(),
                    |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let last = rows.len() - 1;
                        for (n, &i) in rows[range.clone()].iter().enumerate() {
                            let m = &inst.meta.mods[i];
                            let icon = self.icons.get(m.icon_url.as_deref());
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), egui::Sense::hover());
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect.shrink2(Vec2::new(6.0, 2.0)),
                                    CornerRadius::same(12),
                                    t::BUTTON(),
                                );
                            }
                            if range.start + n != last {
                                ui.painter().hline(
                                    rect.shrink2(Vec2::new(20.0, 0.0)).x_range(),
                                    rect.bottom(),
                                    Stroke::new(1.0, t::DIVIDER()),
                                );
                            }
                            let fade = |c: Color32| if m.enabled { c } else { c.gamma_multiply(0.45) };
                            let tile = egui::Rect::from_min_size(
                                egui::pos2(rect.left() + 20.0, rect.center().y - 22.0),
                                Vec2::splat(44.0),
                            );
                            ui.scope(|ui| {
                                if !m.enabled {
                                    ui.set_opacity(0.45);
                                }
                                t::paint_tile(ui, tile, m.title(), icon.as_ref());
                            });
                            let x = tile.right() + 14.0;
                            let name_w = rect.right() - actions_w - file_col - x - 16.0;
                            paint_line(
                                ui,
                                egui::pos2(x, rect.top() + 15.0),
                                m.title(),
                                t::bold_font(15.0),
                                fade(t::HEADING()),
                                name_w,
                            );
                            let (src, color) = match m.source {
                                ModSource::CurseForge { .. } => ("CurseForge", t::CF_COLOR()),
                                ModSource::Modrinth { .. } => ("Modrinth", t::BRAND()),
                                ModSource::Local => ("Added by hand", t::SECONDARY()),
                            };
                            paint_line(
                                ui,
                                egui::pos2(x, rect.top() + 38.0),
                                src,
                                egui::FontId::proportional(13.0),
                                fade(color),
                                name_w,
                            );
                            paint_line(
                                ui,
                                egui::pos2(rect.right() - actions_w - file_col, rect.center().y - 9.0),
                                &m.file_name,
                                egui::FontId::proportional(13.0),
                                fade(t::SECONDARY()),
                                file_col - 16.0,
                            );
                            // Actions: update button + toggle, right-aligned.
                            let mut on = m.enabled;
                            let trect = egui::Rect::from_min_size(
                                egui::pos2(rect.right() - 64.0, rect.center().y - 12.0),
                                Vec2::new(44.0, 24.0),
                            );
                            if place(ui, trect, |ui: &mut egui::Ui| t::toggle(ui, &mut on)).changed() {
                                toggle = Some((m.file_name.clone(), on));
                            }
                            if let Some(u) = updates.iter().find(|u| u.file_name == m.file_name) {
                                let brect = egui::Rect::from_min_size(
                                    egui::pos2(rect.right() - 170.0, rect.center().y - 16.0),
                                    Vec2::new(94.0, 32.0),
                                );
                                let b = place(ui, brect, |ui: &mut egui::Ui| {
                                    t::tinted(ui, "Update", t::BRAND(), t::BRAND_BG(), !busy)
                                        .on_hover_text(format!("Update to {}", u.new_label))
                                });
                                if b.clicked() {
                                    update_one = Some(u.clone());
                                }
                            }
                        }
                    },
                );
            });
        });
        if let Some((name, on)) = toggle {
            if let Err(e) = self.instances[idx].set_mod_enabled(&name, on) {
                self.error(format!("Couldn't change {name}: {e}"));
            }
        }
        if update_all {
            self.update_mods(&ctx, inst, updates.to_vec());
        } else if let Some(u) = update_one {
            self.update_mods(&ctx, inst, vec![u]);
        }
    }

    fn ui_instance_settings(&mut self, ui: &mut egui::Ui, idx: usize) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin { left: 28, right: 28, top: 0, bottom: 24 }).show(ui, |ui| {
                ui.set_max_width(720.0);
                let inst = &mut self.instances[idx];
                let mut changed = false;
                section(ui, "General", "", |ui| {
                    ui.label(t::bold("Name", 14.0));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut inst.meta.name)
                                .desired_width(f32::INFINITY)
                                .margin(Margin::symmetric(12, 9)),
                        )
                        .lost_focus();
                    ui.add_space(6.0);
                    ui.label(t::bold("Folder", 14.0));
                    ui.label(RichText::new(inst.dir.display().to_string()).color(t::SECONDARY()).monospace());
                });
                section(ui, "Java and memory", "Overrides the defaults in Settings for this instance only.", |ui| {
                    let mut custom = inst.meta.memory_mb.is_some();
                    if ui.checkbox(&mut custom, "Custom memory allocation").changed() {
                        inst.meta.memory_mb = custom.then_some(4096);
                        changed = true;
                    }
                    if let Some(mb) = &mut inst.meta.memory_mb {
                        let r = ui.add(egui::Slider::new(mb, 1024..=32768).step_by(512.0).suffix(" MB"));
                        changed |= r.drag_stopped() || r.lost_focus();
                    }
                    ui.add_space(6.0);
                    ui.label(t::bold("Java arguments", 14.0));
                    let mut args = inst.meta.java_args.clone().unwrap_or_default();
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut args)
                            .hint_text("e.g. -XX:+UseG1GC")
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(12, 9)),
                    );
                    if r.changed() {
                        inst.meta.java_args = (!args.trim().is_empty()).then_some(args);
                    }
                    changed |= r.lost_focus();
                });
                if changed {
                    let _ = inst.save();
                }
            });
        });
    }

    // ------------------------------------------------------------- browse

    fn ui_browse(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut search = false;
        let busy = self.jobs.busy();
        let mut install = None;
        let installed: HashSet<String> = self
            .selected_instance()
            .map(|i| {
                i.meta
                    .mods
                    .iter()
                    .filter_map(|m| match &m.source {
                        ModSource::Modrinth { project_id, .. } => Some(project_id.clone()),
                        ModSource::CurseForge { project_id, .. } => Some(project_id.to_string()),
                        ModSource::Local => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let kind = self.browse.results_kind;
        let mut goto_page: Option<u32> = None;

        Self::page(ui, |ui| {
            self.ui_notices(ui);
            // Content type tabs.
            let before = self.browse.kind;
            let opts: Vec<(Kind, &str)> = Kind::ALL.iter().map(|k| (*k, k.label())).collect();
            if t::segmented(ui, &mut self.browse.kind, &opts) {
                if self.browse.kind.modrinth_type() != before.modrinth_type() {
                    self.browse.categories.clear();
                }
                search = true;
            }
            ui.add_space(12.0);
            ui.horizontal_top(|ui| {
                let side_w = 270.0;
                let main_w = (ui.available_width() - side_w - 16.0).max(360.0);
                // Results column.
                ui.allocate_ui_with_layout(Vec2::new(main_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(main_w);
                    let hint = format!("Search {}…", self.browse.kind.label().to_lowercase());
                    let r = t::search_box(ui, &mut self.browse.text, &hint, main_w);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        search = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let sort = t::dropdown(ui, "Sort by", self.browse.sort.label(), 220.0);
                        egui::Popup::menu(&sort).show(|ui| {
                            ui.set_min_width(210.0);
                            for s in Sort::ALL {
                                if ui.selectable_label(self.browse.sort == s, s.label()).clicked() {
                                    self.browse.sort = s;
                                    search = true;
                                }
                            }
                        });
                        let view = t::dropdown(ui, "View", &self.browse.page_size.to_string(), 120.0);
                        egui::Popup::menu(&view).show(|ui| {
                            ui.set_min_width(110.0);
                            for n in [20, 50, 100] {
                                if ui.selectable_label(self.browse.page_size == n, n.to_string()).clicked() {
                                    self.browse.page_size = n;
                                    search = true;
                                }
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(p) = pagination(ui, self.browse.page, self.pages()) {
                                goto_page = Some(p);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    if self.browse.hits.is_empty() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(if busy { "Searching…" } else { "No results" }).color(t::SECONDARY()),
                            );
                        });
                    }
                    for (i, h) in self.browse.hits.iter().enumerate() {
                        let icon = self.icons.get(h.icon_url.as_deref());
                        let have = kind == Kind::Mod && installed.contains(&h.id);
                        if result_card(ui, h, icon.as_ref(), have, busy, main_w) {
                            install = Some(i);
                        }
                        ui.add_space(2.0);
                    }
                    if !self.browse.hits.is_empty() {
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(p) = pagination(ui, self.browse.page, self.pages()) {
                                goto_page = Some(p);
                            }
                        });
                    }
                });
                ui.add_space(16.0);
                // Filter sidebar.
                ui.allocate_ui_with_layout(Vec2::new(side_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(side_w);
                    search |= self.ui_browse_filters(ui, side_w);
                });
            });
        });
        if let Some(p) = goto_page {
            self.browse.page = p;
            self.run_search(&ctx, true);
        } else if search || !self.browse.searched {
            self.run_search(&ctx, false);
        }
        if let Some(i) = install {
            let hit = self.browse.hits[i].clone();
            self.install_hit(&ctx, hit, kind);
        }
    }

    fn pages(&self) -> u32 {
        let per = self.browse.page_size.max(1) as u64;
        self.browse.page_total.div_ceil(per).clamp(1, 10_000) as u32
    }

    /// Right-hand filters. Returns true when a filter changed.
    fn ui_browse_filters(&mut self, ui: &mut egui::Ui, w: f32) -> bool {
        let mut changed = false;
        self.want_versions(&ui.ctx().clone());
        let kind = self.browse.kind;
        // Where installs go.
        if kind != Kind::Modpack && !self.instances.is_empty() {
            t::card(ui, |ui| {
                ui.set_width(w - 32.0);
                ui.label(t::bold("Install to", 15.0));
                let current = self.selected_instance().map(|i| i.meta.name.clone()).unwrap_or_default();
                let mut pick = None;
                egui::ComboBox::from_id_salt("target").selected_text(current).width(w - 32.0).show_ui(ui, |ui| {
                    for (i, inst) in self.instances.iter().enumerate() {
                        if ui.selectable_label(self.selected == Some(i), &inst.meta.name).clicked() {
                            pick = Some(i);
                        }
                    }
                });
                if let Some(i) = pick {
                    self.selected = Some(i);
                    changed = true;
                }
                if ui.checkbox(&mut self.browse.match_instance, "Only show compatible").changed() {
                    changed = true;
                }
            });
            ui.add_space(8.0);
        }
        let cf_missing = self.cf_key().is_none();
        let mut collapsed = std::mem::take(&mut self.browse.collapsed);
        egui::Frame::new().fill(t::RAISED()).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(6)).show(
            ui,
            |ui| {
                ui.set_width(w - 12.0);
                // Category.
                let names: Vec<(String, Option<String>)> = self.category_list(kind);
                if !names.is_empty() {
                    changed |= filter_section(ui, &mut collapsed, "Category", |ui| {
                        let mut c = false;
                        for (name, svg) in &names {
                            let on = self.browse.categories.contains(name);
                            let icon = svg.as_deref().and_then(|s| self.icons.svg(&format!("cat:{name}"), s));
                            if filter_option(ui, &pretty(name), on, icon.as_ref()) {
                                if on {
                                    self.browse.categories.remove(name);
                                } else {
                                    self.browse.categories.insert(name.clone());
                                }
                                c = true;
                            }
                        }
                        c
                    });
                }
                // Environment.
                if matches!(kind, Kind::Mod | Kind::Modpack) {
                    changed |= filter_section(ui, &mut collapsed, "Environment", |ui| {
                        let mut c = false;
                        if filter_option(ui, "Client", self.browse.client_side, None) {
                            self.browse.client_side = !self.browse.client_side;
                            c = true;
                        }
                        if filter_option(ui, "Server", self.browse.server_side, None) {
                            self.browse.server_side = !self.browse.server_side;
                            c = true;
                        }
                        c
                    });
                }
                // Game version and loader (the instance's when matching).
                let locked = self.browse.match_instance && kind != Kind::Modpack && self.selected_instance().is_some();
                let (inst_ver, inst_loader) = self.browse_filters();
                changed |= filter_section(ui, &mut collapsed, "Game version", |ui| {
                    if locked {
                        ui.label(
                            RichText::new(format!("{} (from the instance)", inst_ver.clone().unwrap_or_default()))
                                .color(t::SECONDARY()),
                        );
                        return false;
                    }
                    let mut c = false;
                    let shown: Vec<String> = self
                        .mc_versions
                        .iter()
                        .take(if self.browse.all_versions { usize::MAX } else { 12 })
                        .cloned()
                        .collect();
                    if shown.is_empty() {
                        ui.label(RichText::new("Loading versions…").color(t::SECONDARY()));
                    }
                    for v in shown {
                        let on = self.browse.game_version.as_deref() == Some(v.as_str());
                        if filter_option(ui, &v, on, None) {
                            self.browse.game_version = if on { None } else { Some(v) };
                            c = true;
                        }
                    }
                    if self.mc_versions.len() > 12 {
                        let label = if self.browse.all_versions { "Show fewer" } else { "Show all versions" };
                        if ui.link(label).clicked() {
                            self.browse.all_versions = !self.browse.all_versions;
                        }
                    }
                    c
                });
                if kind.uses_loader() {
                    changed |= filter_section(ui, &mut collapsed, "Loader", |ui| {
                        if locked {
                            let l = inst_loader.map(|l| l.label()).unwrap_or("Any");
                            ui.label(RichText::new(format!("{l} (from the instance)")).color(t::SECONDARY()));
                            return false;
                        }
                        let mut c = false;
                        for l in [LoaderKind::Fabric, LoaderKind::Forge, LoaderKind::NeoForge, LoaderKind::Quilt] {
                            let on = self.browse.loader == Some(l);
                            if filter_option(ui, l.label(), on, None) {
                                self.browse.loader = if on { None } else { Some(l) };
                                c = true;
                            }
                        }
                        c
                    });
                }
                changed |= filter_section(ui, &mut collapsed, "License", |ui| {
                    let on = self.browse.open_source;
                    if filter_option(ui, "Open source", on, None) {
                        self.browse.open_source = !on;
                        return true;
                    }
                    false
                });
                changed |= filter_section(ui, &mut collapsed, "Sources", |ui| {
                    let mut c = false;
                    if filter_option(ui, "Modrinth", self.browse.modrinth, None) {
                        self.browse.modrinth = !self.browse.modrinth;
                        c = true;
                    }
                    if filter_option(ui, "CurseForge", self.browse.curseforge, None) {
                        self.browse.curseforge = !self.browse.curseforge;
                        c = true;
                    }
                    let modrinth_only = !self.browse.categories.is_empty()
                        || self.browse.client_side
                        || self.browse.server_side
                        || self.browse.open_source;
                    let note = if self.browse.curseforge && cf_missing {
                        Some("Add a CurseForge API key in Settings to include CurseForge.")
                    } else if self.browse.curseforge && modrinth_only {
                        Some("Category, environment and license filters only search Modrinth.")
                    } else {
                        None
                    };
                    if let Some(n) = note {
                        ui.add(egui::Label::new(RichText::new(n).color(t::FAINT()).size(12.0)).wrap());
                    }
                    c
                });
            },
        );
        self.browse.collapsed = collapsed;
        changed
    }

    /// Category names for a content type, from Modrinth's tags (with icons)
    /// or a built-in list when offline.
    fn category_list(&self, kind: Kind) -> Vec<(String, Option<String>)> {
        let ty = kind.modrinth_type();
        let mut out: Vec<(String, Option<String>)> = self
            .categories
            .iter()
            .filter(|c| c.project_type == ty && c.header == "categories")
            .map(|c| (c.name.clone(), Some(c.icon.clone()).filter(|i| !i.is_empty())))
            .collect();
        if out.is_empty() {
            out = fallback_categories(kind).iter().map(|n| (n.to_string(), None)).collect();
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    // ------------------------------------------------------------ settings

    /// Settings as a window over the app, like the Modrinth app's.
    fn ui_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let screen = ctx.content_rect();
        let size = Vec2::new((screen.width() - 80.0).min(980.0), (screen.height() - 80.0).min(680.0));
        let frame = egui::Frame::new()
            .fill(t::PAGE())
            .corner_radius(CornerRadius::same(18))
            .stroke(Stroke::new(1.0, t::DIVIDER()))
            .inner_margin(Margin::same(0));
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("settings")).frame(frame).show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            // Header.
            ui.allocate_ui_with_layout(
                Vec2::new(size.x, 64.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add_space(24.0);
                    ui.label(t::heading("Settings", 20.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(16.0);
                        if t::icon_button(ui, Glyph::Close, 36.0, "Close").clicked() {
                            close = true;
                        }
                    });
                },
            );
            let (line, _) = ui.allocate_exact_size(Vec2::new(size.x, 1.0), egui::Sense::hover());
            ui.painter().rect_filled(line, 0.0, t::DIVIDER());
            let body_h = size.y - 65.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Left tabs.
                ui.allocate_ui_with_layout(Vec2::new(250.0, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_min_size(Vec2::new(250.0, body_h));
                    ui.add_space(14.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (tab, g, label) in SETTINGS_TABS {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            if settings_tab_button(ui, g, label, self.settings_tab == tab).clicked() {
                                self.settings_tab = tab;
                            }
                        });
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.add_space(24.0);
                            ui.label(RichText::new(os_label()).color(t::FAINT()).size(12.0));
                        });
                        ui.horizontal(|ui| {
                            ui.add_space(24.0);
                            ui.label(
                                RichText::new(format!("UniLoader {}", env!("CARGO_PKG_VERSION")))
                                    .color(t::FAINT())
                                    .size(12.0),
                            );
                        });
                    });
                });
                let (sep, _) = ui.allocate_exact_size(Vec2::new(1.0, body_h), egui::Sense::hover());
                ui.painter().rect_filled(sep, 0.0, t::DIVIDER());
                // Tab content.
                let content_w = size.x - 251.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(content_w, body_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_min_size(Vec2::new(content_w, body_h));
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            egui::Frame::new().inner_margin(Margin::symmetric(28, 22)).show(ui, |ui| {
                                ui.set_width(content_w - 56.0);
                                self.ui_notices(ui);
                                match self.settings_tab {
                                    SettingsTab::Appearance => self.settings_appearance(ui),
                                    SettingsTab::Account => self.settings_account(ui, ctx),
                                    SettingsTab::CurseForge => self.settings_curseforge(ui),
                                    SettingsTab::Privacy => settings_privacy(ui),
                                    SettingsTab::Java => self.settings_java(ui, ctx),
                                    SettingsTab::Defaults => self.settings_defaults(ui),
                                    SettingsTab::Resources => self.settings_resources(ui, ctx),
                                    SettingsTab::Import => self.settings_import(ui, ctx),
                                    SettingsTab::Themes => self.settings_themes(ui),
                                }
                            });
                        });
                    },
                );
            });
        });
        if close || modal.should_close() {
            self.settings_open = false;
        }
    }

    fn save_prefs(&mut self) {
        self.save_library();
    }

    fn settings_appearance(&mut self, ui: &mut egui::Ui) {
        ui.label(t::bold("Color theme", 16.0));
        ui.label(RichText::new("Select your preferred color theme for UniLoader.").color(t::SECONDARY()));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (theme, name) in [(Theme::Dark, "Dark"), (Theme::Light, "Light"), (Theme::Oled, "OLED")] {
                if theme_card(ui, theme, name, self.library.prefs.theme == theme).clicked() {
                    self.library.prefs.theme = theme;
                    t::set_theme(ui.ctx(), theme);
                    self.save_prefs();
                }
            }
        });
        ui.add_space(26.0);
        self.settings_logo(ui);
        ui.add_space(26.0);
        self.settings_colors(ui);
        ui.add_space(26.0);
        self.settings_background(ui);
        ui.add_space(26.0);
        let mut changed = false;
        t::setting_row(ui, "Minimize launcher", "Minimize UniLoader when a Minecraft process starts.", |ui| {
            changed |= t::toggle(ui, &mut self.library.prefs.minimize_on_launch).changed();
        });
        t::setting_row(ui, "Show play time", "Show how long you've played each instance in the library.", |ui| {
            changed |= t::toggle(ui, &mut self.library.prefs.show_play_time).changed();
        });
        t::setting_row(ui, "Default landing page", "Change the page UniLoader opens on.", |ui| {
            let cur = if self.library.prefs.default_page == "library" { "Library" } else { "Home" };
            let r = t::dropdown(ui, "Page", cur, 170.0);
            egui::Popup::menu(&r).align(egui::RectAlign::RIGHT_END).show(|ui| {
                ui.set_min_width(160.0);
                for (key, label) in [("home", "Home"), ("library", "Library")] {
                    if ui.selectable_label(self.library.prefs.default_page == key, label).clicked() {
                        self.library.prefs.default_page = key.into();
                        changed = true;
                    }
                }
            });
        });
        if changed {
            self.save_prefs();
        }
    }

    /// The window icon in the user's logo and colors, with a counter that
    /// changes whenever the icon does.
    pub fn window_icon(&self) -> Option<(u64, std::sync::Arc<egui::IconData>)> {
        self.logo.icon.clone()
    }

    fn logo_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let p = &self.library.prefs;
        self.logo.texture(ctx, p.logo, p.custom_logo.as_deref(), t::BRAND(), p.logo_colors)
    }

    fn settings_logo(&mut self, ui: &mut egui::Ui) {
        use uniloader_core::instance::LogoStyle;
        ui.label(t::bold("App logo", 16.0));
        ui.label(
            RichText::new("Shown in the window, the taskbar and the sidebar. The simple logo uses your accent color.")
                .color(t::SECONDARY()),
        );
        ui.add_space(10.0);
        let p = &self.library.prefs;
        self.logo_previews.update(ui.ctx(), p.custom_logo.as_deref(), t::BRAND(), p.logo_colors);
        let mut pick: Option<LogoStyle> = None;
        let mut choose_file = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let current = self.library.prefs.logo;
            for (style, name) in
                [(LogoStyle::Complex, "Complex"), (LogoStyle::Simple, "Simple"), (LogoStyle::Custom, "Your own")]
            {
                let tex = match style {
                    LogoStyle::Complex => self.logo_previews.complex.clone(),
                    LogoStyle::Simple => self.logo_previews.simple.clone(),
                    LogoStyle::Custom => self.logo_previews.custom.clone(),
                };
                let selected = current == style;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(132.0, 150.0), egui::Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let border = if selected {
                    t::BRAND()
                } else if resp.hovered() {
                    t::BUTTON_HOVER()
                } else {
                    t::DIVIDER()
                };
                ui.painter().rect(
                    rect,
                    CornerRadius::same(14),
                    t::RAISED(),
                    Stroke::new(2.0, border),
                    egui::StrokeKind::Inside,
                );
                let pic =
                    egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 58.0), Vec2::splat(84.0));
                match &tex {
                    Some(tex) => {
                        egui::Image::new(tex).paint_at(ui, pic);
                    }
                    None => {
                        ui.painter().rect_stroke(
                            pic.shrink(6.0),
                            CornerRadius::same(12),
                            Stroke::new(1.5, t::FAINT()),
                            egui::StrokeKind::Inside,
                        );
                        t::glyph(
                            ui,
                            egui::Rect::from_center_size(pic.center(), Vec2::splat(26.0)),
                            Glyph::Plus,
                            t::SECONDARY(),
                        );
                    }
                }
                let c = egui::pos2(rect.left() + 22.0, rect.bottom() - 22.0);
                ui.painter().circle_stroke(
                    c,
                    7.0,
                    Stroke::new(2.0, if selected { t::BRAND() } else { t::SECONDARY() }),
                );
                if selected {
                    ui.painter().circle_filled(c, 3.5, t::BRAND());
                }
                ui.painter().text(
                    egui::pos2(c.x + 16.0, c.y),
                    egui::Align2::LEFT_CENTER,
                    name,
                    t::bold_font(14.0),
                    t::HEADING(),
                );
                if resp.clicked() {
                    if style == LogoStyle::Custom && tex.is_none() {
                        choose_file = true;
                    } else {
                        pick = Some(style);
                    }
                }
            }
        });
        if self.library.prefs.custom_logo.is_some() {
            ui.add_space(8.0);
            if t::glyph_button(ui, Glyph::Folder, "Change your logo…", false, true).clicked() {
                choose_file = true;
            }
        }
        ui.add_space(14.0);
        self.settings_logo_colors(ui);
        if choose_file {
            if let Some(src) = crate::dialogs::pick_image() {
                match crate::logo::import_custom(&src) {
                    Ok(dest) => {
                        self.library.prefs.custom_logo = Some(dest);
                        pick = Some(LogoStyle::Custom);
                    }
                    Err(e) => self.error(e),
                }
            }
        }
        if let Some(style) = pick {
            self.library.prefs.logo = style;
            self.save_prefs();
        }
    }

    /// Colors for the anvil and the rings of the bundled logos.
    /// Settings > Themes: saved looks the user can swap between.
    fn settings_themes(&mut self, ui: &mut egui::Ui) {
        use uniloader_core::instance::{SavedTheme, VisualStyle};
        ui.label(t::bold("Themes", 16.0));
        ui.label(
            RichText::new(
                "Save your current look as a theme: color theme, accent and tint colors or gradients, \
                 background and its opacity, blur and invert, and the logo with its colors. \
                 Apply a theme to switch everything back in one click.",
            )
            .color(t::SECONDARY()),
        );
        ui.add_space(12.0);
        let mut save_new = false;
        ui.horizontal(|ui| {
            let n = self.library.prefs.saved_themes.len() + 1;
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.theme_name)
                    .hint_text(format!("Theme {n}"))
                    .desired_width(260.0)
                    .margin(Margin::symmetric(10, 8)),
            );
            save_new |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            save_new |= t::glyph_button(ui, Glyph::Plus, "Save current look", false, true).clicked();
        });
        if save_new {
            let id = self.library.prefs.next_theme_id();
            let name = match self.theme_name.trim() {
                "" => format!("Theme {}", self.library.prefs.saved_themes.len() + 1),
                n => n.to_string(),
            };
            let style = self.capture_look(id);
            self.library.prefs.saved_themes.push(SavedTheme { id, name, style });
            self.theme_name.clear();
            self.save_prefs();
        }
        ui.add_space(18.0);

        let active = self.library.prefs.active_theme();
        let default_style = VisualStyle::default();
        let default_active = self.library.prefs.visual() == default_style;
        enum Act {
            Apply(VisualStyle),
            Update(u64),
            Rename(u64, String),
            Delete(u64),
        }
        let mut act = None;
        let themes = self.library.prefs.saved_themes.clone();
        let card_w = 236.0;
        let cols = ((ui.available_width() + 14.0) / (card_w + 14.0)).floor().max(1.0) as usize;
        let mut entries: Vec<Option<&SavedTheme>> = vec![None];
        entries.extend(themes.iter().map(Some));
        for row in entries.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for entry in row {
                    let (id, name, style, is_active) = match entry {
                        None => (0, "UniLoader default", &default_style, default_active),
                        Some(th) => (th.id, th.name.as_str(), &th.style, active == Some(th.id)),
                    };
                    ui.allocate_ui(Vec2::new(card_w, 260.0), |ui| {
                        ui.set_width(card_w);
                        let logo = self.theme_logo(ui.ctx(), id, style);
                        t::card(ui, |ui| {
                            ui.set_width(card_w - 28.0);
                            theme_preview(ui, style, &logo, card_w - 28.0);
                            ui.add_space(8.0);
                            match &mut self.theme_rename {
                                Some((rid, text)) if *rid == id => {
                                    let r = ui.add(
                                        egui::TextEdit::singleline(text)
                                            .id(egui::Id::unique(("theme-rename", id)))
                                            .desired_width(card_w - 28.0)
                                            .margin(Margin::symmetric(8, 6)),
                                    );
                                    if r.lost_focus() {
                                        act = Some(Act::Rename(id, text.trim().to_string()));
                                    }
                                }
                                _ => {
                                    ui.horizontal(|ui| {
                                        ui.label(t::bold(name, 15.0).color(t::HEADING()));
                                        if is_active {
                                            ui.label(t::bold("Active", 12.0).color(t::BRAND()));
                                        }
                                    });
                                }
                            }
                            ui.label(RichText::new(describe_look(style)).size(12.5).color(t::SECONDARY()));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let label = if is_active { "Applied" } else { "Apply" };
                                if t::primary(ui, label, 34.0, !is_active).clicked() {
                                    act = Some(Act::Apply(style.clone()));
                                }
                                if id != 0 {
                                    if t::icon_button(ui, Glyph::Update, 34.0, "Save the current look into this theme")
                                        .clicked()
                                    {
                                        act = Some(Act::Update(id));
                                    }
                                    if t::icon_button(ui, Glyph::Sliders, 34.0, "Rename").clicked() {
                                        self.theme_rename = Some((id, name.to_string()));
                                        ui.memory_mut(|m| m.request_focus(egui::Id::unique(("theme-rename", id))));
                                    }
                                    if t::icon_button(ui, Glyph::Close, 34.0, "Delete this theme").clicked() {
                                        act = Some(Act::Delete(id));
                                    }
                                }
                            });
                        });
                    });
                }
            });
            ui.add_space(14.0);
        }
        if themes.is_empty() {
            ui.label(
                RichText::new("No saved themes yet. Set up a look in Appearance, then save it here.").color(t::FAINT()),
            );
        }

        match act {
            None => {}
            Some(Act::Apply(style)) => self.apply_look(ui.ctx(), &style),
            Some(Act::Update(id)) => {
                let style = self.capture_look(id);
                if let Some(th) = self.library.prefs.saved_themes.iter_mut().find(|t| t.id == id) {
                    th.style = style;
                }
                self.theme_logos.remove(&id);
                self.save_prefs();
            }
            Some(Act::Rename(id, name)) => {
                self.theme_rename = None;
                if let Some(th) = self.library.prefs.saved_themes.iter_mut().find(|t| t.id == id) {
                    if !name.is_empty() {
                        th.name = name;
                    }
                }
                self.save_prefs();
            }
            Some(Act::Delete(id)) => {
                let prefs = &mut self.library.prefs;
                let gone = prefs.saved_themes.iter().position(|t| t.id == id).map(|i| prefs.saved_themes.remove(i));
                // Remove the theme's copy of a custom logo if nothing uses it now.
                if let Some(logo) = gone.and_then(|t| t.style.custom_logo) {
                    let used = prefs.custom_logo.as_ref() == Some(&logo)
                        || prefs.saved_themes.iter().any(|t| t.style.custom_logo.as_ref() == Some(&logo));
                    if !used && logo.starts_with(themes_dir()) {
                        let _ = std::fs::remove_file(&logo);
                    }
                }
                self.theme_logos.remove(&id);
                self.save_prefs();
            }
        }
    }

    /// The current look, with a custom logo copied so the theme keeps it
    /// even after the user picks another logo.
    fn capture_look(&mut self, id: u64) -> uniloader_core::instance::VisualStyle {
        if let Some(src) = self.library.prefs.custom_logo.clone() {
            let dir = themes_dir();
            if !src.starts_with(&dir) && src.exists() {
                let dest = dir.join(format!("{id}-logo.png"));
                let copied = std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(&src, &dest));
                match copied {
                    // Point the current look at the copy too, so it shows as this theme.
                    Ok(_) => self.library.prefs.custom_logo = Some(dest),
                    Err(e) => self.error(format!("Couldn't keep the custom logo with the theme: {e}")),
                }
            }
        }
        self.library.prefs.visual()
    }

    fn apply_look(&mut self, ctx: &egui::Context, style: &uniloader_core::instance::VisualStyle) {
        let p = &mut self.library.prefs;
        p.apply_visual(style);
        t::set_theme(ctx, p.theme);
        t::set_colors(ctx, colors_of(p));
        self.logo_part = None;
        self.save_prefs();
    }

    fn theme_logo(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        style: &uniloader_core::instance::VisualStyle,
    ) -> egui::TextureHandle {
        if let Some((s, tex)) = self.theme_logos.get(&id) {
            if s == style {
                return tex.clone();
            }
        }
        let brand = t::palette_for(style.theme).brand;
        let accent = style.accent.map_or(brand, |[r, g, b]| Color32::from_rgb(r, g, b));
        let tex = crate::logo::thumbnail(
            ctx,
            &format!("theme-logo-{id}"),
            style.logo,
            style.custom_logo.as_deref(),
            accent,
            style.logo_colors,
        );
        self.theme_logos.insert(id, (style.clone(), tex.clone()));
        tex
    }

    fn settings_logo_colors(&mut self, ui: &mut egui::Ui) {
        use uniloader_core::instance::LogoStyle;
        ui.label(t::bold("Logo colors", 15.0));
        let custom = self.library.prefs.logo == LogoStyle::Custom;
        ui.label(
            RichText::new(if custom {
                "These color the Complex and Simple logos; your own picture keeps its colors."
            } else {
                "Recolor the anvil and the rings. Default keeps the original colors (Simple uses your accent)."
            })
            .color(t::SECONDARY()),
        );
        ui.add_space(8.0);
        let colors = self.library.prefs.logo_colors;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (part, label, c) in [(0u8, "Anvil", colors.anvil), (1, "Rings", colors.rings)] {
                let sel = self.logo_part == Some(part);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(150.0, 38.0), egui::Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().rect(
                    r,
                    CornerRadius::same(12),
                    if sel { t::BUTTON() } else { t::RAISED() },
                    Stroke::new(1.5, if sel { t::HEADING() } else { t::DIVIDER() }),
                    egui::StrokeKind::Inside,
                );
                let dot = egui::pos2(r.left() + 20.0, r.center().y);
                match c {
                    Some(c) => {
                        ui.painter().circle_filled(dot, 9.0, Color32::from_rgb(c[0], c[1], c[2]));
                    }
                    None => {
                        ui.painter().circle_stroke(dot, 8.0, Stroke::new(1.5, t::FAINT()));
                    }
                }
                let text = format!("{label}: {}", if c.is_some() { "custom" } else { "default" });
                ui.painter().text(
                    egui::pos2(r.left() + 38.0, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    text,
                    t::bold_font(13.0),
                    t::HEADING(),
                );
                if resp.clicked() {
                    self.logo_part = if sel { None } else { Some(part) };
                }
            }
        });
        let Some(part) = self.logo_part else { return };
        ui.add_space(10.0);
        let current = if part == 0 { colors.anvil } else { colors.rings };
        let mut rgb = current.unwrap_or(if part == 0 { [0xF1, 0x64, 0x36] } else { [0x1B, 0xD9, 0x6A] });
        let mut set: Option<Option<[u8; 3]>> = None;
        let mut save = false;
        ui.horizontal_top(|ui| {
            let (changed, released) = t::color_wheel(ui, &mut self.wheel_tex, &mut rgb, 150.0);
            if changed {
                set = Some(Some(rgb));
            }
            save |= released;
            ui.add_space(20.0);
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(340.0);
                    for hex in
                        [0xF16436, 0x1BD96A, 0x4F9CFF, 0x8B5CF6, 0xFF5DA2, 0xFF496E, 0xF5D547, 0x2CD4D9, 0xFFFFFF]
                    {
                        let c = [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8];
                        if t::swatch(ui, Color32::from_rgb(c[0], c[1], c[2]), current == Some(c)).clicked() {
                            set = Some(Some(c));
                            save = true;
                        }
                    }
                });
                ui.add_space(6.0);
                let mut hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                let r =
                    ui.add(egui::TextEdit::singleline(&mut hex).desired_width(110.0).margin(Margin::symmetric(10, 8)));
                if r.changed() {
                    if let Some(c) = parse_hex(&hex) {
                        set = Some(Some(c));
                        save = true;
                    }
                }
                ui.add_space(6.0);
                if t::secondary(ui, "Back to default", current.is_some()).clicked() {
                    set = Some(None);
                    save = true;
                }
            });
        });
        if let Some(v) = set {
            let lc = &mut self.library.prefs.logo_colors;
            if part == 0 {
                lc.anvil = v;
            } else {
                lc.rings = v;
            }
        }
        if save {
            self.save_prefs();
        }
    }

    fn settings_colors(&mut self, ui: &mut egui::Ui) {
        ui.label(t::bold("Colors", 16.0));
        ui.label(
            RichText::new(
                "Pick the accent color (the green by default) and an optional tint for the app's backgrounds. \
                 Turn on Gradient to blend two colors.",
            )
            .color(t::SECONDARY()),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if t::segmented(
                ui,
                &mut self.color_target,
                &[(ColorTarget::Accent, "Accent color"), (ColorTarget::Tint, "Background tint")],
            ) {
                self.color_stop = 0;
            }
        });
        ui.add_space(10.0);
        let accent = self.color_target == ColorTarget::Accent;
        let (first, second) = {
            let p = &self.library.prefs;
            if accent {
                (p.accent, p.accent2)
            } else {
                (p.tint, p.tint2)
            }
        };
        let default_first = if accent { [0x1B, 0xD9, 0x6A] } else { [0x4F, 0x9C, 0xFF] };
        let default_second = if accent { [0x4F, 0x9C, 0xFF] } else { [0xA0, 0x6C, 0xFF] };
        let mut gradient = second.is_some();
        // What each control changes: Some(new value) for first/second.
        let mut new_first: Option<Option<[u8; 3]>> = None;
        let mut new_second: Option<Option<[u8; 3]>> = None;
        let mut save = false;
        t::setting_row(ui, "Gradient", "Blend from one color to another.", |ui| {
            if t::toggle(ui, &mut gradient).changed() {
                new_second = Some(gradient.then_some(default_second));
                if gradient && first.is_none() {
                    new_first = Some(Some(default_first));
                }
                self.color_stop = if gradient { 1 } else { 0 };
                save = true;
            }
        });
        if !gradient {
            self.color_stop = 0;
        }
        if gradient {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, label, c) in
                    [(0u8, "Start", first.unwrap_or(default_first)), (1, "End", second.unwrap_or(default_second))]
                {
                    let sel = self.color_stop == i;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(110.0, 36.0), egui::Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    ui.painter().rect(
                        r,
                        CornerRadius::same(12),
                        if sel { t::BUTTON() } else { t::RAISED() },
                        Stroke::new(1.5, if sel { t::HEADING() } else { t::DIVIDER() }),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().circle_filled(
                        egui::pos2(r.left() + 20.0, r.center().y),
                        9.0,
                        Color32::from_rgb(c[0], c[1], c[2]),
                    );
                    ui.painter().text(
                        egui::pos2(r.left() + 38.0, r.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        t::bold_font(14.0),
                        t::HEADING(),
                    );
                    if resp.clicked() {
                        self.color_stop = i;
                    }
                }
                // Preview of the gradient.
                let (r, _) = ui.allocate_exact_size(Vec2::new(160.0, 24.0), egui::Sense::hover());
                let (a, b) = (first.unwrap_or(default_first), second.unwrap_or(default_second));
                for i in 0..32 {
                    let t0 = i as f32 / 32.0;
                    let c = t::mix(
                        Color32::from_rgb(a[0], a[1], a[2]),
                        Color32::from_rgb(b[0], b[1], b[2]),
                        t0 + 1.0 / 64.0,
                    );
                    let x0 = r.left() + t0 * r.width();
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(x0, r.top()),
                            egui::pos2(x0 + r.width() / 32.0 + 0.5, r.bottom()),
                        ),
                        0.0,
                        c,
                    );
                }
            });
            ui.add_space(12.0);
        }
        let editing_second = gradient && self.color_stop == 1;
        let current = if editing_second { second } else { first };
        let mut rgb = current.unwrap_or(if editing_second { default_second } else { default_first });
        let mut set: Option<Option<[u8; 3]>> = None;
        ui.horizontal_top(|ui| {
            let (changed, released) = t::color_wheel(ui, &mut self.wheel_tex, &mut rgb, 180.0);
            if changed {
                set = Some(Some(rgb));
            }
            save |= released;
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.label(t::bold("Presets", 14.0));
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(340.0);
                    for hex in
                        [0x1BD96A, 0x4F9CFF, 0x8B5CF6, 0xFF5DA2, 0xFF496E, 0xFFA347, 0xF5D547, 0x2CD4D9, 0xFFFFFF]
                    {
                        let c = [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8];
                        if t::swatch(ui, Color32::from_rgb(c[0], c[1], c[2]), current == Some(c)).clicked() {
                            set = Some(Some(c));
                            save = true;
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(t::bold("Hex", 14.0));
                let mut hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                let r =
                    ui.add(egui::TextEdit::singleline(&mut hex).desired_width(110.0).margin(Margin::symmetric(10, 8)));
                if r.changed() {
                    if let Some(c) = parse_hex(&hex) {
                        set = Some(Some(c));
                        save = true;
                    }
                }
                ui.add_space(8.0);
                let label = if accent { "Reset to green" } else { "Remove tint" };
                if t::secondary(ui, label, first.is_some() || second.is_some()).clicked() {
                    new_first = Some(None);
                    new_second = Some(None);
                    save = true;
                }
            });
        });
        if let Some(v) = set {
            if editing_second {
                new_second = Some(v);
            } else {
                new_first = Some(v);
            }
        }
        if new_first.is_some() || new_second.is_some() {
            let p = &mut self.library.prefs;
            let (f, s2) = if accent { (&mut p.accent, &mut p.accent2) } else { (&mut p.tint, &mut p.tint2) };
            if let Some(v) = new_first {
                *f = v;
            }
            if let Some(v) = new_second {
                *s2 = v;
            }
            t::set_colors(ui.ctx(), colors_of(&self.library.prefs));
        }
        if save {
            self.save_prefs();
        }
    }

    fn settings_background(&mut self, ui: &mut egui::Ui) {
        ui.label(t::bold("Custom background", 16.0));
        ui.label(RichText::new("Show a picture, GIF or MP4 video behind UniLoader.").color(t::SECONDARY()));
        ui.add_space(10.0);
        let mut save = false;
        ui.horizontal(|ui| {
            if t::glyph_button(ui, Glyph::Folder, "Choose file…", false, true).clicked() {
                if let Some(p) = crate::dialogs::pick_background() {
                    self.library.prefs.background = Some(p);
                    save = true;
                }
            }
            if self.library.prefs.background.is_some() && t::secondary(ui, "Remove", true).clicked() {
                self.library.prefs.background = None;
                save = true;
            }
            let name = self
                .library
                .prefs
                .background
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "None".into());
            ui.label(RichText::new(name).color(t::TEXT()));
        });
        ui.add_space(12.0);
        let on = self.library.prefs.background.is_some();
        ui.add_enabled_ui(on, |ui| {
            t::setting_row(ui, "Opacity", "How strongly the background shows through.", |ui| {
                let mut pct = (self.library.prefs.background_opacity * 100.0).round();
                let r = ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix("%").step_by(1.0));
                if r.changed() {
                    self.library.prefs.background_opacity = pct / 100.0;
                }
                save |= r.drag_stopped() || (r.changed() && !r.dragged());
            });
            t::setting_row(
                ui,
                "Invert colors",
                "Flip the background's colors, e.g. to turn a light picture dark.",
                |ui| {
                    save |= t::toggle(ui, &mut self.library.prefs.background_invert).changed();
                },
            );
            t::setting_row(ui, "Blur", "Soften the background so text stays easy to read.", |ui| {
                // Blurring is redone on release, not on every slider step.
                let mut v = self.blur_edit.unwrap_or(self.library.prefs.background_blur);
                let r = ui.add(egui::Slider::new(&mut v, 0.0..=40.0).suffix(" px").step_by(1.0));
                if r.dragged() {
                    self.blur_edit = Some(v);
                } else if r.drag_stopped() || r.changed() {
                    self.blur_edit = None;
                    self.library.prefs.background_blur = v;
                    save = true;
                }
            });
        });
        if save {
            self.save_prefs();
        }
    }

    fn settings_java(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(t::bold("Java installations", 16.0));
        ui.label(
            RichText::new(
                "Minecraft picks a Java version per game version. Leave a row empty to let UniLoader \
                 download the right one from Mojang when needed.",
            )
            .color(t::SECONDARY()),
        );
        ui.add_space(16.0);
        let busy = self.java_busy;
        for major in [25u32, 21, 17, 8] {
            let text = self.java_edit.entry(major).or_insert_with(|| {
                self.library.prefs.java_paths.get(&major).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
            });
            ui.label(t::bold(format!("Java {major} location"), 15.0));
            ui.add_space(4.0);
            let mut commit = false;
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 450.0).max(160.0);
                let r = ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text("/path/to/java")
                        .desired_width(w)
                        .margin(Margin::symmetric(12, 9)),
                );
                commit |= r.lost_focus();
                let path = text.trim();
                let ok = !path.is_empty() && std::path::Path::new(path).is_file();
                let (g, c) = if ok { (Glyph::Check, t::BRAND()) } else { (Glyph::Close, t::RED()) };
                if !path.is_empty() {
                    t::inline_glyph(ui, g, 18.0, c);
                } else {
                    ui.add_space(26.0);
                }
                if t::glyph_button(ui, Glyph::Download, "Install recommended", false, !busy).clicked() {
                    self.java_busy = true;
                    let root = GameRoot::new(paths::game_root_dir());
                    self.jobs.spawn(ctx, "Installing Java…", move |r| {
                        match java::install_major(&root, major, &|s| r.progress(s)) {
                            Ok(path) => Outcome::JavaInstalled { major, path },
                            Err(e) => Outcome::Error(format!("Couldn't install Java {major}: {e}")),
                        }
                    });
                }
                if t::glyph_button(ui, Glyph::Search, "Detect", false, !busy).clicked() {
                    self.java_busy = true;
                    let root = GameRoot::new(paths::game_root_dir());
                    self.jobs.spawn_quiet(ctx, move |_| Outcome::JavaFound {
                        found: java::detect(&root),
                        for_major: Some(major),
                    });
                }
                if t::glyph_button(ui, Glyph::Folder, "Browse", false, true).clicked() {
                    if let Some(p) = crate::dialogs::pick_java() {
                        *text = p.to_string_lossy().into_owned();
                        commit = true;
                    }
                }
            });
            if commit {
                let p = text.trim().to_string();
                if p.is_empty() {
                    self.library.prefs.java_paths.remove(&major);
                } else {
                    self.library.prefs.java_paths.insert(major, PathBuf::from(p));
                }
                self.save_prefs();
            }
            ui.add_space(16.0);
        }
        if !self.java_found.is_empty() {
            ui.label(t::bold("Found on this PC", 15.0));
            ui.add_space(4.0);
            for j in &self.java_found {
                ui.horizontal(|ui| {
                    t::badge(ui, format!("Java {}", j.major), t::BRAND(), t::BRAND_BG());
                    ui.label(RichText::new(&j.version).color(t::TEXT()));
                    ui.label(RichText::new(j.path.display().to_string()).monospace().size(12.0).color(t::FAINT()));
                });
            }
        }
    }

    fn settings_defaults(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.label(t::bold("Default instance options", 16.0));
        ui.label(RichText::new("Used by every instance that doesn't set its own.").color(t::SECONDARY()));
        ui.add_space(16.0);
        ui.label(t::bold("Memory allocated", 15.0));
        ui.horizontal(|ui| {
            let r = ui.add(egui::Slider::new(&mut self.settings_memory, 1024..=32768).step_by(512.0).suffix(" MB"));
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.library.default_memory_mb = Some(self.settings_memory);
                changed = true;
            }
        });
        ui.add_space(16.0);
        ui.label(t::bold("Java arguments", 15.0));
        let r = ui.add(
            egui::TextEdit::singleline(&mut self.library.prefs.default_java_args)
                .hint_text("-XX:+UseG1GC")
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(12, 9)),
        );
        changed |= r.lost_focus();
        ui.add_space(16.0);
        t::setting_row(ui, "Fullscreen", "Start Minecraft in fullscreen.", |ui| {
            changed |= t::toggle(ui, &mut self.library.prefs.fullscreen).changed();
        });
        ui.add_enabled_ui(!self.library.prefs.fullscreen, |ui| {
            ui.label(t::bold("Window size", 15.0));
            ui.label(RichText::new("Leave empty to let Minecraft choose.").color(t::SECONDARY()));
            ui.horizontal(|ui| {
                for (label, v) in
                    [("Width", &mut self.library.prefs.window_width), ("Height", &mut self.library.prefs.window_height)]
                {
                    ui.label(RichText::new(label).color(t::TEXT()));
                    let mut s = v.map(|n| n.to_string()).unwrap_or_default();
                    let r =
                        ui.add(egui::TextEdit::singleline(&mut s).desired_width(90.0).margin(Margin::symmetric(10, 8)));
                    if r.changed() {
                        *v = s.trim().parse().ok();
                    }
                    changed |= r.lost_focus();
                    ui.add_space(10.0);
                }
            });
        });
        if changed {
            self.save_prefs();
        }
    }

    fn settings_resources(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.sizes.is_none() {
            self.sizes = Some((u64::MAX, u64::MAX));
            self.jobs.spawn_quiet(ctx, |_| {
                Outcome::Sizes(dir_size(&paths::data_dir().join("icons")), dir_size(&paths::game_root_dir()))
            });
        }
        let mut changed = false;
        ui.label(t::bold("Resource management", 16.0));
        ui.add_space(12.0);
        for (label, dir) in [
            ("Instances folder", self.instances_root.clone()),
            ("Game files and Java", paths::game_root_dir()),
            ("App data", paths::data_dir()),
        ] {
            t::setting_row(ui, label, &dir.display().to_string(), |ui| {
                if t::glyph_button(ui, Glyph::Folder, "Open", false, true).clicked() {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = open::that(&dir);
                }
            });
        }
        let (icons, game) = self.sizes.unwrap_or((u64::MAX, u64::MAX));
        let size = |n: u64| if n == u64::MAX { "Measuring…".to_string() } else { human_bytes(n) };
        t::setting_row(ui, "Icon cache", &format!("Mod and pack icons: {}", size(icons)), |ui| {
            if t::secondary(ui, "Clear cache", icons != u64::MAX).clicked() {
                let _ = std::fs::remove_dir_all(paths::data_dir().join("icons"));
                self.sizes = None;
                self.info("Icon cache cleared. Icons download again as you browse.");
            }
        });
        t::setting_row(ui, "Shared game files", &format!("Libraries, assets and Java: {}", size(game)), |_| {});
        t::setting_row(ui, "Maximum concurrent downloads", "How many files UniLoader downloads at once.", |ui| {
            let r = ui.add(egui::Slider::new(&mut self.library.prefs.max_concurrent_downloads, 1..=32));
            changed |= r.drag_stopped() || (r.changed() && !r.dragged());
        });
        t::setting_row(
            ui,
            "Reuse other launchers' files",
            "Copy libraries and assets the Modrinth App or Minecraft Launcher already downloaded, instead of downloading them again.",
            |ui| {
                changed |= t::toggle(ui, &mut self.library.prefs.reuse_other_launchers).changed();
            },
        );
        if changed {
            self.apply_download_prefs();
            self.save_prefs();
        }
    }

    fn settings_import(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(t::bold("Modrinth App", 16.0));
        ui.label(
            RichText::new(
                "Use your Modrinth App instances in UniLoader. They stay where they are, so both apps keep working.",
            )
            .color(t::SECONDARY()),
        );
        ui.add_space(10.0);
        let mut import = None;
        match &mut self.mr_profiles {
            None => {
                if t::glyph_button(ui, Glyph::Search, "Find Modrinth App instances", false, true).clicked() {
                    self.scan_modrinth(ctx);
                }
            }
            Some(list) if list.is_empty() => {
                ui.label(RichText::new("No Modrinth App instances found on this PC.").color(t::FAINT()));
            }
            Some(list) => {
                for (p, pick) in list.iter_mut() {
                    let known = self.library.instance_dirs.contains(&p.dir);
                    ui.horizontal(|ui| {
                        ui.add_enabled(!known, egui::Checkbox::without_text(pick));
                        let icon = self.icons.get(p.icon.as_ref().map(|i| i.to_string_lossy()).as_deref());
                        t::tile(ui, 40.0, &p.name, icon.as_ref());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(t::bold(&p.name, 15.0));
                            let mut sub = format!("{} {}", p.loader.label(), p.game_version);
                            if known {
                                sub.push_str("  ·  already in UniLoader");
                            }
                            ui.label(RichText::new(sub).color(t::SECONDARY()));
                        });
                    });
                    ui.add_space(6.0);
                }
                let picked: Vec<AppProfile> = list
                    .iter()
                    .filter(|(p, s)| *s && !self.library.instance_dirs.contains(&p.dir))
                    .map(|(p, _)| p.clone())
                    .collect();
                ui.add_space(6.0);
                if t::primary(ui, &format!("Import {} instance(s)", picked.len()), 38.0, !picked.is_empty()).clicked() {
                    import = Some(picked);
                }
            }
        }
        if let Some(p) = import {
            self.import_modrinth(ctx, p);
        }
        ui.add_space(24.0);
        ui.label(t::bold("CurseForge", 16.0));
        ui.label(RichText::new("Add instances from the CurseForge app's Instances folder.").color(t::SECONDARY()));
        ui.add_space(10.0);
        if t::glyph_button(ui, Glyph::Download, "Import CurseForge instances", false, true).clicked() {
            self.settings_open = false;
            self.open_cf_import(None);
        }
    }

    fn settings_account(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Microsoft accounts", "Needed to play. Add as many as you like and pick which one plays. Sign-ins stay on this PC.", |ui| {
            let active = self.accounts.active.clone();
            let list: Vec<(String, String)> =
                self.accounts.accounts.iter().map(|a| (a.name.clone(), a.uuid.clone())).collect();
            if list.is_empty() {
                ui.label(RichText::new("Not signed in.").color(t::SECONDARY()));
            }
            let (mut switch, mut remove) = (None, None);
            for (name, uuid) in &list {
                let is_active = active.as_deref() == Some(uuid.as_str());
                ui.horizontal(|ui| {
                    t::tile(ui, 40.0, name, None);
                    ui.vertical(|ui| {
                        ui.label(t::bold(name, 15.0));
                        if is_active {
                            ui.label(RichText::new("Playing as this account").color(t::BRAND()).size(12.0));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if t::secondary(ui, "Sign out", true).clicked() {
                            remove = Some(uuid.clone());
                        }
                        if !is_active && t::secondary(ui, "Use", true).clicked() {
                            switch = Some(uuid.clone());
                        }
                    });
                });
                ui.add_space(4.0);
            }
            if let Some(uuid) = switch {
                self.accounts.active = Some(uuid);
                let _ = self.accounts.save();
            }
            if let Some(uuid) = remove {
                self.accounts.remove(&uuid);
                let _ = self.accounts.save();
            }
            ui.add_space(6.0);
            ui.add_space(6.0);
            if let Some(dc) = &self.device_code {
                t::card_with(ui, t::BRAND_BG(), |ui| {
                    ui.label(RichText::new("In the browser window that opened, enter this code:").color(t::HEADING()));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&dc.user_code).monospace().size(24.0).strong().color(t::BRAND()));
                        if t::secondary(ui, "Copy", true).clicked() {
                            ui.ctx().copy_text(dc.user_code.clone());
                        }
                    });
                    ui.hyperlink(&dc.verification_uri);
                    ui.label(RichText::new("Waiting for you to finish signing in…").color(t::TEXT()));
                });
            } else {
                let label = if list.is_empty() { "Sign in with Microsoft" } else { "Add another account" };
                if t::primary(ui, label, 38.0, true).clicked() {
                    self.start_sign_in(ctx, false);
                }
                ui.add_space(4.0);
                if ui
                    .link(RichText::new("Trouble signing in? Use a code in your browser instead").color(t::SECONDARY()).size(12.0))
                    .clicked()
                {
                    self.start_sign_in(ctx, true);
                }
            }
            ui.add_space(10.0);
            egui::CollapsingHeader::new(RichText::new("Advanced: use your own Azure app id").color(t::SECONDARY()))
                .id_salt("own-azure-id")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_client_id)
                                .hint_text("Leave empty to use UniLoader's")
                                .desired_width(360.0)
                                .margin(Margin::symmetric(12, 9)),
                        );
                        if t::secondary(ui, "Save", true).clicked() {
                            let c = self.settings_client_id.trim().to_string();
                            if c.is_empty() || uniloader_core::instance::is_app_id(&c) {
                                self.library.msa_client_id = (!c.is_empty()).then_some(c);
                                self.save_library();
                            } else {
                                self.settings_client_id.clear();
                                self.library.msa_client_id = None;
                                self.save_library();
                                self.info("That isn't an Azure app id (it looks like 00000000-0000-0000-0000-000000000000). Using UniLoader's built-in one.");
                            }
                        }
                    });
                    ui.label(
                        RichText::new(
                            "Only for developers with their own Mojang-approved app. Most people never need this.",
                        )
                        .color(t::FAINT())
                        .size(12.0),
                    );
                });
        });
    }

    /// Microsoft sign-in: a sign-in window showing Microsoft's own page, like
    /// the official launcher. Falls back to a code shown in the app when the
    /// window can't open (no WebView2, or not on Windows).
    fn start_sign_in(&mut self, ctx: &egui::Context, use_code: bool) {
        let client_id = self.library.client_id();
        self.jobs.spawn(ctx, "Signing in…", move |r| {
            let req = auth::begin_login(&client_id);
            let window = if use_code { SignInWindow::Unavailable } else { sign_in_window(&req.url) };
            match window {
                SignInWindow::Done(url) => {
                    r.progress("Signing in to Minecraft…".to_string());
                    return match auth::finish_login(&client_id, &req, &url) {
                        Ok(acc) => Outcome::SignedIn(acc),
                        Err(e) => Outcome::Error(e.to_string()),
                    };
                }
                SignInWindow::Closed => {
                    return Outcome::Info("The sign-in window was closed before sign-in finished.".into())
                }
                SignInWindow::Unavailable => {}
            }
            let dc = match auth::start_device_code(&client_id) {
                Ok(dc) => dc,
                Err(e) => return Outcome::Error(format!("Microsoft sign-in failed: {e}")),
            };
            r.send(Outcome::DeviceCode(dc.clone()));
            let _ = open::that(&dc.verification_uri);
            match auth::finish_device_code(&client_id, &dc) {
                Ok(acc) => Outcome::SignedIn(acc),
                Err(e) => Outcome::Error(format!("Microsoft sign-in failed: {e}")),
            }
        });
    }

    fn settings_curseforge(&mut self, ui: &mut egui::Ui) {
        section(
            ui,
            "CurseForge API key",
            "Lets UniLoader search and download from CurseForge. Modrinth needs nothing.",
            |ui| {
                let mut save = false;
                let mut confirm = false;
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.settings_key)
                            .password(true)
                            .hint_text("Paste your API key")
                            .desired_width(360.0)
                            .margin(Margin::symmetric(12, 9)),
                    );
                    // Save as soon as the key is pasted or typed, not only on "Save".
                    save |= r.changed();
                    confirm |= r.lost_focus() && self.cf_key().is_some();
                    if t::secondary(ui, "Paste", true).clicked() {
                        if let Some(text) = clipboard_text() {
                            self.settings_key = text;
                            save = true;
                            confirm = true;
                        } else {
                            self.error("Couldn't read the clipboard. Click the box and press Ctrl+V instead.");
                        }
                    }
                    if t::secondary(ui, "Save", true).clicked() {
                        save = true;
                        confirm = true;
                    }
                });
                if save {
                    let k = clean_key(&self.settings_key);
                    let new = (!k.is_empty()).then_some(k);
                    if new != self.library.curseforge_api_key {
                        self.library.curseforge_api_key = new;
                        self.save_library();
                        self.home_requested = false;
                        self.metadata_fetched.clear();
                        // Drop "add your key" notices now that there is one.
                        if self.cf_key().is_some() {
                            self.notices.retain(|n| !n.text.contains("API key"));
                        }
                    }
                }
                if confirm && self.cf_key().is_some() && self.cf_key_checked != self.cf_key() {
                    // Saved; now ask CurseForge whether the key actually works.
                    self.cf_key_checked = self.cf_key();
                    let key = self.cf_key().unwrap_or_default();
                    self.jobs.spawn(ui.ctx(), "Checking your CurseForge key…", move |_| {
                        match uniloader_core::curseforge::api::CurseForge::new(key).verify() {
                            Ok(()) => Outcome::Info("CurseForge key saved and working.".into()),
                            Err(e) => Outcome::Error(format!(
                                "CurseForge key saved, but CurseForge didn't accept it ({e}). \
                                 Copy it again from console.curseforge.com → API keys."
                            )),
                        }
                    });
                }
                ui.label(
                    RichText::new(match self.cf_key() {
                        Some(_) => "A key is saved. CurseForge results are included.",
                        None => "No key saved yet.",
                    })
                    .color(if self.cf_key().is_some() { t::BRAND() } else { t::FAINT() })
                    .size(12.0),
                );
                if ui.link("Get a free key at console.curseforge.com").clicked() {
                    let _ = open::that("https://console.curseforge.com/");
                }
            },
        );
    }

    fn open_new_instance(&mut self, ctx: &egui::Context) {
        self.new_instance = Some(NewInstance {
            name: String::new(),
            mc: String::new(),
            loader: LoaderKind::Fabric,
            loader_version: String::new(),
        });
        self.want_versions(ctx);
    }

    /// Load the Minecraft release list once, for the version pickers.
    fn want_versions(&mut self, ctx: &egui::Context) {
        if self.mc_versions.is_empty() && !self.versions_requested {
            self.versions_requested = true;
            self.jobs.spawn_quiet(ctx, |_| match launcher::version::minecraft_releases() {
                Ok(v) => Outcome::Versions(v),
                Err(e) => Outcome::Error(format!("Couldn't load Minecraft versions: {e}")),
            });
        }
    }

    fn ui_new_instance(&mut self, ctx: &egui::Context) {
        let Some(ni) = &mut self.new_instance else { return };
        let mut open = true;
        let mut create = false;
        egui::Window::new("New instance")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(RichText::new("Name").color(t::TEXT()));
                ui.add(
                    egui::TextEdit::singleline(&mut ni.name)
                        .hint_text("My instance")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 8)),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Minecraft version").color(t::TEXT()));
                if ni.mc.is_empty() {
                    if let Some(v) = self.mc_versions.first() {
                        ni.mc = v.clone();
                    }
                }
                let shown = if ni.mc.is_empty() { "Loading…".to_string() } else { ni.mc.clone() };
                egui::ComboBox::from_id_salt("mcver").selected_text(shown).width(380.0).height(320.0).show_ui(
                    ui,
                    |ui| {
                        for v in &self.mc_versions {
                            ui.selectable_value(&mut ni.mc, v.clone(), v);
                        }
                    },
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Mod loader").color(t::TEXT()));
                t::segmented(
                    ui,
                    &mut ni.loader,
                    &[
                        (LoaderKind::Vanilla, "Vanilla"),
                        (LoaderKind::Fabric, "Fabric"),
                        (LoaderKind::Quilt, "Quilt"),
                        (LoaderKind::Forge, "Forge"),
                        (LoaderKind::NeoForge, "NeoForge"),
                    ],
                );
                if ni.loader != LoaderKind::Vanilla {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Loader version").color(t::TEXT()));
                    ui.add(
                        egui::TextEdit::singleline(&mut ni.loader_version)
                            .hint_text("Leave empty for the latest")
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(10, 8)),
                    );
                }
                ui.add_space(12.0);
                let ok = !ni.name.trim().is_empty() && !ni.mc.is_empty();
                if t::primary(ui, "Create instance", 40.0, ok).clicked() {
                    create = true;
                }
            });
        if create {
            let ni = self.new_instance.take().expect("open");
            let root = self.instances_root.clone();
            self.jobs.spawn(ctx, "Creating instance…", move |_| {
                let version = if ni.loader == LoaderKind::Vanilla || !ni.loader_version.trim().is_empty() {
                    ni.loader_version.trim().to_string()
                } else {
                    match launcher::loaders::latest_version(ni.loader, &ni.mc) {
                        Ok(v) => v,
                        Err(e) => return Outcome::Error(e.to_string()),
                    }
                };
                match Instance::create(&root, &ni.name, &ni.mc, Loader { kind: ni.loader, version }) {
                    Ok(inst) => Outcome::Instance {
                        note: Some(format!("Created {}.", inst.meta.name)),
                        inst,
                        report: Default::default(),
                    },
                    Err(e) => Outcome::Error(format!("Couldn't create the instance: {e}")),
                }
            });
            return;
        }
        if !open {
            self.new_instance = None;
        }
    }

    fn ui_cf_import(&mut self, ctx: &egui::Context) {
        let Some(imp) = &mut self.cf_import else { return };
        let mut open = true;
        let mut start = None;
        let mut choose = false;
        egui::Window::new("Import from CurseForge")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "UniLoader uses your CurseForge instances where they are. It only adds a small uniloader.json to each one, and CurseForge keeps working with them.",
                    )
                    .color(t::TEXT()),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let text = if imp.root.as_os_str().is_empty() {
                        "No Instances folder found".into()
                    } else {
                        imp.root.display().to_string()
                    };
                    ui.label(RichText::new(text).monospace().color(t::SECONDARY()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if t::secondary(ui, "Choose folder…", true).clicked() {
                            choose = true;
                        }
                    });
                });
                ui.add_space(6.0);
                egui::Frame::new()
                    .stroke(Stroke::new(1.0, t::DIVIDER()))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if imp.found.is_empty() {
                                ui.label(
                                    RichText::new(
                                        "No CurseForge instances here. Pick the folder that holds your instance folders (each has a minecraftinstance.json).",
                                    )
                                    .color(t::SECONDARY()),
                                );
                            }
                            for (_, name, on) in &mut imp.found {
                                ui.checkbox(on, name.as_str());
                            }
                        });
                    });
                ui.add_space(10.0);
                let n = imp.found.iter().filter(|f| f.2).count();
                let label = format!("Import {n} instance{}", if n == 1 { "" } else { "s" });
                if t::primary(ui, &label, 40.0, n > 0).clicked() {
                    start = Some(imp.found.iter().filter(|f| f.2).map(|f| f.0.clone()).collect::<Vec<_>>());
                }
            });
        if choose {
            if let Some(dir) = crate::dialogs::pick_folder("CurseForge Instances folder") {
                if instance_import::is_curseforge_instance(&dir) {
                    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.cf_import = Some(CfImport {
                        root: dir.parent().map(PathBuf::from).unwrap_or_default(),
                        found: vec![(dir, name, true)],
                    });
                } else {
                    self.open_cf_import(Some(dir));
                }
            }
            return;
        }
        if let Some(dirs) = start {
            self.cf_import = None;
            let key = self.cf_key();
            self.jobs.spawn(ctx, "Importing CurseForge instances…", move |r| {
                let mut ok = Vec::new();
                let mut errors = Vec::new();
                for (i, d) in dirs.iter().enumerate() {
                    r.progress(format!("Importing {}/{}", i + 1, dirs.len()));
                    let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let copied = copy_with_progress(r, d, &name).and_then(|copy| {
                        instance_import::adopt(&copy).map_err(|e| e.to_string()).map(|inst| (copy, inst))
                    });
                    match copied {
                        Ok((copy, mut inst)) => {
                            catalog::fetch_metadata(&mut inst, key.as_deref());
                            ok.push((d.clone(), copy))
                        }
                        Err(e) => errors.push(format!("Couldn't import {}: {e}", d.display())),
                    }
                }
                Outcome::Adopted { dirs: ok, errors }
            });
            return;
        }
        if !open {
            self.cf_import = None;
        }
    }
}

/// Copy another app's instance into UniLoader, reporting progress in MB.
fn copy_with_progress(r: &crate::jobs::Reporter, src: &std::path::Path, name: &str) -> Result<PathBuf, String> {
    let last = std::cell::Cell::new(0u64);
    uniloader_core::instance::copy_instance_folder(src, name, &|done, total| {
        let mb = done / 1_000_000;
        if mb != last.get() {
            last.set(mb);
            r.progress(format!("Copying {name}: {mb} / {} MB", total / 1_000_000));
        }
    })
    .map_err(|e| e.to_string())
}

fn section(ui: &mut egui::Ui, title: &str, subtitle: &str, add: impl FnOnce(&mut egui::Ui)) {
    t::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(t::bold(title, 17.0));
        if !subtitle.is_empty() {
            ui.label(RichText::new(subtitle).color(t::SECONDARY()));
        }
        ui.add_space(8.0);
        add(ui);
    });
    ui.add_space(12.0);
}

/// One line of text painted at `pos`, cut with an ellipsis at `max_w`.
fn paint_line(ui: &egui::Ui, pos: egui::Pos2, text: &str, font: egui::FontId, color: Color32, max_w: f32) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat { font_id: font, color, ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(10.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos, galley, color);
}

/// Wrapped description limited to `rows` lines.
fn summary(ui: &mut egui::Ui, text: &str, rows: usize) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat { font_id: egui::FontId::proportional(14.0), color: t::TEXT(), ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: ui.available_width(),
        max_rows: rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, t::TEXT());
}

fn source_tag(ui: &mut egui::Ui, source: Source) {
    match source {
        Source::Modrinth => t::badge(ui, "Modrinth", t::BRAND(), t::BRAND_BG()),
        Source::CurseForge => t::badge(ui, "CurseForge", t::CF_COLOR(), t::CF_BG()),
    }
}

fn downloads(ui: &mut egui::Ui, n: u64) {
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.label(RichText::new(format!("{} downloads", t::human(n))).color(t::TEXT()));
    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
    t::glyph(ui, r, Glyph::Download, t::SECONDARY());
}

/// "Fabric 0.16.5 · Minecraft 1.20.1"
fn instance_kind(inst: &Instance) -> String {
    format!("{}  ·  Minecraft {}", inst.meta.loader.label(), inst.meta.minecraft_version)
}

fn is_downloaded(inst: &Instance) -> bool {
    matches!(inst.meta.origin, Origin::CurseForgePack { .. } | Origin::ModrinthPack { .. })
}

fn dirs_appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn played_text(ts: Option<u64>) -> Option<String> {
    let ts = ts?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let d = now.saturating_sub(ts);
    Some(match d {
        0..=119 => "just now".into(),
        120..=3599 => format!("{} minutes ago", d / 60),
        3600..=7199 => "an hour ago".into(),
        7200..=86_399 => format!("{} hours ago", d / 3600),
        86_400..=172_799 => "yesterday".into(),
        172_800..=1_209_599 => format!("{} days ago", d / 86_400),
        _ => format!("{} weeks ago", d / 604_800),
    })
}

impl App {
    /// Headless design review only: show a screen with sample results.
    #[doc(hidden)]
    pub fn demo(&mut self, view: &str, hits: Vec<Hit>) {
        let (view, theme) = view.split_once('@').unwrap_or((view, "dark"));
        let theme = match theme {
            "light" => Theme::Light,
            "oled" => Theme::Oled,
            _ => Theme::Dark,
        };
        t::set_theme(&self.ctx, theme);
        self.cf_import = None;
        self.view = match view {
            "home" => View::Home,
            "instance" => View::Instance,
            "browse" => View::Browse,
            _ => View::Library,
        };
        self.metadata_fetched.extend(self.instances.iter().map(|i| i.dir.clone()));
        if view == "instance" {
            self.selected = Some(0);
        }
        if let Some(tab) = view.strip_prefix("settings") {
            self.settings_open = true;
            self.settings_tab = match tab {
                "-java" => SettingsTab::Java,
                "-resources" => SettingsTab::Resources,
                "-themes" => SettingsTab::Themes,
                _ => SettingsTab::Appearance,
            };
        }
        if view == "settings-themes" {
            use uniloader_core::instance::{LogoColors, LogoStyle, SavedTheme, VisualStyle};
            let base = VisualStyle::default();
            let looks = [
                (
                    "Midnight anvil",
                    VisualStyle {
                        theme: Theme::Oled,
                        accent: Some([0x3B, 0x82, 0xF6]),
                        logo_colors: LogoColors { anvil: Some([0x3B, 0x82, 0xF6]), rings: Some([0x8B, 0x5C, 0xF6]) },
                        ..base.clone()
                    },
                ),
                (
                    "Sunset",
                    VisualStyle {
                        accent: Some([0xFF, 0x5D, 0xA2]),
                        accent2: Some([0xFF, 0xA5, 0x3B]),
                        tint: Some([0xD9, 0x2C, 0x8A]),
                        tint2: Some([0xFF, 0x8A, 0x3B]),
                        background: Some("sunset.mp4".into()),
                        logo: LogoStyle::Simple,
                        ..base.clone()
                    },
                ),
                ("Daylight", VisualStyle { theme: Theme::Light, accent: Some([0x10, 0xB9, 0x81]), ..base.clone() }),
            ];
            for (i, (name, style)) in looks.into_iter().enumerate() {
                self.library.prefs.saved_themes.push(SavedTheme { id: i as u64 + 1, name: name.into(), style });
            }
            let first = self.library.prefs.saved_themes[0].style.clone();
            self.library.prefs.apply_visual(&first);
            t::set_theme(&self.ctx, first.theme);
            t::set_colors(&self.ctx, colors_of(&self.library.prefs));
        }
        self.home_requested = true;
        self.home_packs = hits.iter().take(6).cloned().collect();
        self.browse.hits = hits;
        self.mc_versions = ["1.21.4", "1.21.3", "1.21.1", "1.20.6", "1.20.4", "1.20.1", "1.19.2", "1.18.2", "1.16.5"]
            .map(String::from)
            .to_vec();
        self.versions_requested = true;
        self.browse.total = 19_380;
        self.browse.page_total = 19_380;
        self.browse.kind = Kind::Mod;
        self.browse.results_kind = Kind::Mod;
        self.browse.searched = true;
        self.browse.text = "storage".into();
    }

    /// Paint the custom background (if any) on the bottom layer. Returns
    /// true when one is showing.
    fn paint_background(&mut self, ctx: &egui::Context) -> bool {
        use crate::background::{cover_uv, Background, Look};
        let p = &self.library.prefs;
        let wash = t::tint_gradient().is_some();
        let opacity = p.background_opacity;
        let image = match p.background.clone() {
            None => {
                self.background = None;
                None
            }
            Some(path) => {
                let look = Look { blur: p.background_blur, invert: p.background_invert };
                match &mut self.background {
                    Some(b) if b.is(&path, look) => {}
                    Some(b) => b.retarget(ctx, &path, look),
                    None => self.background = Some(Background::start(ctx, &path, look)),
                }
                let b = self.background.as_mut().expect("set above");
                // Play only while UniLoader is the window in use.
                let active = ctx.input(|i| {
                    let v = i.viewport();
                    v.focused.unwrap_or(true) && !v.minimized.unwrap_or(false)
                });
                b.set_paused(!active);
                let err = b.error.take();
                let tex = b.texture(ctx).map(|t| (t.id(), t.resolution_vec2()));
                if let Some(e) = err {
                    self.error(e);
                }
                tex
            }
        };
        if image.is_none() && !wash {
            return false;
        }
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(rect, 0.0, t::CHROME());
        if let Some((id, size)) = image {
            painter.image(id, rect, cover_uv(size, rect), Color32::WHITE.gamma_multiply(opacity.clamp(0.0, 1.0)));
        }
        if wash {
            t::paint_tint_wash(&painter, rect, if image.is_some() { 0.3 } else { 0.45 });
        }
        true
    }

    /// Headless design review only: custom colors and background.
    #[doc(hidden)]
    /// For screenshots: the packs on the home page.
    pub fn demo_home_packs(&mut self, packs: Vec<Hit>) {
        self.home_packs = packs;
    }

    /// For screenshots: recolor the logo's anvil and rings.
    pub fn demo_logo_colors(&mut self, anvil: [u8; 3], rings: [u8; 3], simple: bool) {
        use uniloader_core::instance::{LogoColors, LogoStyle};
        self.library.prefs.logo_colors = LogoColors { anvil: Some(anvil), rings: Some(rings) };
        self.library.prefs.logo = if simple { LogoStyle::Simple } else { LogoStyle::Complex };
        self.logo_part = Some(0);
    }

    pub fn demo_style(&mut self, colors: t::Colors, background: Option<PathBuf>, blur: f32) {
        let p = &mut self.library.prefs;
        (p.accent, p.accent2, p.tint, p.tint2) = (colors.accent, colors.accent2, colors.tint, colors.tint2);
        self.library.prefs.background = background;
        self.library.prefs.background_blur = blur;
        self.library.prefs.background_opacity = 0.8;
        t::set_colors(&self.ctx, colors);
    }

    /// Draw one frame.
    fn install_banner(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::top("install-banner")
            .resizable(false)
            .frame(egui::Frame::new().fill(t::ORANGE_BG()).inner_margin(Margin::symmetric(20, 10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "UniLoader is running from inside a zip, so Windows will delete this copy. \
                             Taskbar pins and shortcuts to it will break.",
                        )
                        .color(t::HEADING()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if t::secondary(ui, "Not now", true).clicked() {
                            self.from_temp = false;
                        }
                        if t::primary(ui, "Install UniLoader", 34.0, true).clicked() {
                            match crate::install::install_and_relaunch() {
                                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                                Err(e) => self.error(e),
                            }
                        }
                    });
                });
            });
    }

    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        for o in self.jobs.poll() {
            self.handle(o);
        }
        self.icons.poll(&ctx);
        // Fill in names and icons for every instance in the background.
        for idx in 0..self.instances.len() {
            self.maybe_fetch_metadata(&ctx, idx);
        }

        // Custom background behind everything; panels turn see-through over it.
        let has_bg = self.paint_background(&ctx);
        let see = |c: Color32, a: f32| {
            if has_bg {
                Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0) as u8)
            } else {
                c
            }
        };
        let (chrome, page) = (see(t::CHROME(), 0.72), see(t::PAGE(), 0.5));
        if self.from_temp {
            self.install_banner(ui, &ctx);
        }
        egui::Panel::left("nav")
            .exact_size(68.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(chrome))
            .show(ui, |ui| self.ui_nav(ui));
        egui::Panel::top("topbar")
            .exact_size(52.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(chrome).inner_margin(Margin { left: 28, right: 20, top: 0, bottom: 0 }))
            .show(ui, |ui| self.ui_topbar(ui));
        let sheet = egui::Frame::new()
            .fill(page)
            .corner_radius(CornerRadius { nw: 16, ne: 0, sw: 0, se: 0 })
            .stroke(Stroke::new(1.0, t::DIVIDER()));
        egui::CentralPanel::default().frame(sheet).show(ui, |ui| match self.view {
            View::Home => self.ui_home(ui),
            View::Library => self.ui_library(ui),
            View::Instance => self.ui_instance(ui),
            View::Browse => self.ui_browse(ui),
        });
        self.ui_settings(&ctx);
        self.ui_cf_import(&ctx);
        self.ui_new_instance(&ctx);
    }
}

/// Put a widget at a fixed rect without moving the layout cursor (overlays
/// inside rows that were already allocated).
fn place(ui: &mut egui::Ui, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui) -> egui::Response) -> egui::Response {
    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    add(&mut child)
}

/// One search result in Modrinth's list style. Returns true when Install was clicked.
fn result_card(
    ui: &mut egui::Ui,
    h: &Hit,
    icon: Option<&egui::TextureHandle>,
    installed: bool,
    busy: bool,
    w: f32,
) -> bool {
    let mut install = false;
    t::card(ui, |ui| {
        ui.set_width(w - 32.0);
        ui.horizontal_top(|ui| {
            t::tile(ui, 88.0, &h.title, icon);
            ui.add_space(6.0);
            let right_w = 190.0;
            let text_w = (ui.available_width() - right_w).max(140.0);
            ui.vertical(|ui| {
                ui.set_width(text_w);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let title = egui::Label::new(t::bold(&h.title, 18.0)).truncate().sense(egui::Sense::click());
                    if ui.add(title).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        let _ = open::that(&h.page_url);
                    }
                    let by = egui::Label::new(RichText::new(format!("by {}", h.author)).color(t::SECONDARY()))
                        .sense(egui::Sense::click());
                    let r = ui.add(by).on_hover_text("Open the project page");
                    let ext = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover()).0;
                    t::glyph(ui, ext, Glyph::External, t::SECONDARY());
                    if r.clicked() {
                        let _ = open::that(&h.page_url);
                    }
                });
                summary(ui, &h.summary, 2);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for c in h.categories.iter().take(3) {
                        t::chip(ui, pretty(c));
                    }
                    if h.categories.len() > 3 {
                        t::chip(ui, format!("+{}", h.categories.len() - 3));
                    }
                    if h.source == Source::CurseForge {
                        t::badge(ui, "CurseForge", t::CF_COLOR(), t::CF_BG());
                    }
                });
            });
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if installed {
                    t::glyph_button(ui, Glyph::Check, "Installed", true, false);
                } else if t::glyph_button(ui, Glyph::Plus, "Install", true, !busy).clicked() {
                    install = true;
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if h.follows > 0 {
                            ui.label(RichText::new(group_digits(h.follows)).color(t::TEXT()));
                            t::inline_glyph(ui, Glyph::Heart, 15.0, t::SECONDARY());
                            ui.add_space(8.0);
                        }
                        ui.label(RichText::new(t::human(h.downloads)).color(t::TEXT()));
                        t::inline_glyph(ui, Glyph::Download, 15.0, t::SECONDARY());
                    });
                });
                if let Some(when) = ago(&h.updated) {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new(when).color(t::TEXT()));
                            t::inline_glyph(ui, Glyph::Clock, 15.0, t::SECONDARY());
                        });
                    })
                    .response
                    .on_hover_text("Last updated");
                }
            });
        });
    });
    install
}

/// "1 2 … 969 >" page buttons (right-to-left layout). Returns the page clicked.
fn pagination(ui: &mut egui::Ui, page: u32, pages: u32) -> Option<u32> {
    if pages <= 1 {
        return None;
    }
    let mut out = None;
    let mut items: Vec<Option<u32>> = Vec::new();
    fn push(items: &mut Vec<Option<u32>>, p: u32) {
        if !items.contains(&Some(p)) {
            items.push(Some(p));
        }
    }
    push(&mut items, 0);
    if page > 2 {
        items.push(None);
    }
    for p in page.saturating_sub(1)..=(page + 1).min(pages - 1) {
        push(&mut items, p);
    }
    if page + 3 < pages {
        items.push(None);
    }
    push(&mut items, pages - 1);
    ui.spacing_mut().item_spacing.x = 4.0;
    // Right-to-left: next arrow first.
    let arrow = |ui: &mut egui::Ui, g: Glyph, enabled: bool| {
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::click());
        if enabled && resp.hovered() {
            ui.painter().circle_filled(r.center(), 16.0, t::BUTTON());
        }
        t::glyph(ui, r.shrink(8.0), g, if enabled { t::HEADING() } else { t::FAINT() });
        enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    };
    if arrow(ui, Glyph::ChevronRight, page + 1 < pages) {
        out = Some(page + 1);
    }
    for it in items.iter().rev() {
        match it {
            Some(p) => {
                let sel = *p == page;
                let galley_text = (p + 1).to_string();
                let w = (galley_text.len() as f32 * 9.0 + 16.0).max(32.0);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), egui::Sense::click());
                let fill = if sel {
                    t::BRAND_BG()
                } else if resp.hovered() {
                    t::BUTTON()
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(r, CornerRadius::same(255), fill);
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    galley_text,
                    t::bold_font(14.0),
                    if sel { t::BRAND() } else { t::HEADING() },
                );
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel {
                    out = Some(*p);
                }
            }
            None => {
                ui.label(RichText::new("…").color(t::SECONDARY()));
            }
        }
    }
    if arrow(ui, Glyph::ChevronLeft, page > 0) {
        out = Some(page - 1);
    }
    out
}

/// Collapsible sidebar section with a bold header and chevron.
fn filter_section(
    ui: &mut egui::Ui,
    collapsed: &mut HashSet<&'static str>,
    title: &'static str,
    add: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let closed = collapsed.contains(title);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 40.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        t::bold_font(15.0),
        t::HEADING(),
    );
    let g = if closed { Glyph::ChevronDown } else { Glyph::ChevronUp };
    t::glyph(
        ui,
        egui::Rect::from_center_size(egui::pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(16.0)),
        g,
        t::TEXT(),
    );
    if resp.clicked() {
        if closed {
            collapsed.remove(title);
        } else {
            collapsed.insert(title);
        }
    }
    let mut changed = false;
    if !closed {
        egui::Frame::new().inner_margin(Margin { left: 6, right: 6, top: 0, bottom: 8 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            changed = add(ui);
        });
    }
    let y = ui.cursor().top();
    ui.painter().hline(rect.x_range(), y, Stroke::new(1.0, t::DIVIDER()));
    changed
}

/// A checkable filter row with an optional icon. Returns true when clicked.
fn filter_option(ui: &mut egui::Ui, label: &str, on: bool, icon: Option<&egui::TextureHandle>) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() || on {
        ui.painter().rect_filled(rect, CornerRadius::same(8), if on { t::BRAND_BG() } else { t::BUTTON() });
    }
    let color = if on { t::BRAND() } else { t::TEXT() };
    let mut x = rect.left() + 8.0;
    if let Some(tex) = icon {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 8.0), Vec2::splat(16.0));
        egui::Image::new(tex).tint(if on { t::BRAND() } else { Color32::WHITE }).paint_at(ui, r);
        x += 24.0;
    }
    ui.painter().text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, label, t::bold_font(14.0), color);
    if on {
        t::glyph(
            ui,
            egui::Rect::from_center_size(egui::pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(14.0)),
            Glyph::Check,
            t::BRAND(),
        );
    }
    resp.clicked()
}

/// "kitchen-sink" -> "Kitchen Sink"
fn pretty(name: &str) -> String {
    name.split('-')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "2026-12-15T16:17:32Z" -> "Yesterday", "3 weeks ago", "Last year"...
fn ago(rfc3339: &str) -> Option<String> {
    let date = rfc3339.get(..10)?;
    let mut it = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64 / 86_400;
    let days = (now - days_from_civil(y, m, d)).max(0);
    Some(match days {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => format!("{days} days ago"),
        7..=13 => "Last week".into(),
        14..=29 => format!("{} weeks ago", days / 7),
        30..=59 => "Last month".into(),
        60..=364 => format!("{} months ago", days / 30),
        365..=729 => "Last year".into(),
        _ => format!("{} years ago", days / 365),
    })
}

/// Modrinth's category names, for when its tag list can't be fetched.
fn fallback_categories(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Mod => &[
            "adventure",
            "cursed",
            "decoration",
            "economy",
            "equipment",
            "food",
            "game-mechanics",
            "library",
            "magic",
            "management",
            "minigame",
            "mobs",
            "optimization",
            "social",
            "storage",
            "technology",
            "transportation",
            "utility",
            "worldgen",
        ],
        Kind::Modpack => &[
            "adventure",
            "challenging",
            "combat",
            "kitchen-sink",
            "lightweight",
            "magic",
            "multiplayer",
            "optimization",
            "quests",
            "technology",
        ],
        Kind::ResourcePack => &[
            "combat",
            "cursed",
            "decoration",
            "modded",
            "realistic",
            "simplistic",
            "themed",
            "tweaks",
            "utility",
            "vanilla-like",
        ],
        Kind::Shader => &["cartoon", "cursed", "fantasy", "realistic", "semi-realistic", "vanilla-like"],
        Kind::DataPack => &[
            "adventure",
            "cursed",
            "decoration",
            "economy",
            "equipment",
            "food",
            "game-mechanics",
            "library",
            "magic",
            "management",
            "minigame",
            "mobs",
            "optimization",
            "social",
            "storage",
            "technology",
            "transportation",
            "utility",
            "worldgen",
        ],
    }
}

enum CardClick {
    None,
    Open,
    Play,
}

fn lib_sort_label(s: LibSort) -> &'static str {
    match s {
        LibSort::Name => "Name",
        LibSort::LastPlayed => "Last played",
        LibSort::PlayTime => "Play time",
        LibSort::GameVersion => "Game version",
    }
}

fn lib_group_label(g: LibGroup) -> &'static str {
    match g {
        LibGroup::None => "None",
        LibGroup::Loader => "Loader",
        LibGroup::GameVersion => "Game version",
        LibGroup::Source => "Source",
    }
}

fn lib_group_key(inst: &Instance, g: LibGroup) -> String {
    match g {
        LibGroup::None => String::new(),
        LibGroup::Loader => inst.meta.loader.kind.label().to_string(),
        LibGroup::GameVersion => inst.meta.minecraft_version.clone(),
        LibGroup::Source => match inst.meta.origin {
            Origin::Created => "Created in UniLoader",
            Origin::CurseForgeInstance { .. } | Origin::CurseForgePack { .. } => "CurseForge",
            Origin::ModrinthPack { .. } => "Modrinth",
        }
        .to_string(),
    }
}

/// "1.21.1" -> [1, 21, 1] so versions sort by number.
fn version_key(v: &str) -> Vec<u32> {
    v.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect()
}

fn play_time_text(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

const SETTINGS_TABS: [(SettingsTab, Glyph, &str); 9] = [
    (SettingsTab::Appearance, Glyph::Brush, "Appearance"),
    (SettingsTab::Themes, Glyph::Palette, "Themes"),
    (SettingsTab::Account, Glyph::User, "Account"),
    (SettingsTab::CurseForge, Glyph::Key, "CurseForge"),
    (SettingsTab::Privacy, Glyph::Shield, "Privacy"),
    (SettingsTab::Java, Glyph::Cup, "Java installations"),
    (SettingsTab::Defaults, Glyph::Sliders, "Default instance options"),
    (SettingsTab::Resources, Glyph::Gauge, "Resource management"),
    (SettingsTab::Import, Glyph::Box, "Import"),
];

fn settings_tab_button(ui: &mut egui::Ui, g: Glyph, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(222.0, 40.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if selected {
        t::BRAND_BG()
    } else if resp.hovered() {
        t::BUTTON()
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    let fg = if selected { t::BRAND() } else { t::TEXT() };
    t::glyph(
        ui,
        egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.center().y - 9.0), Vec2::splat(18.0)),
        g,
        fg,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 40.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        t::bold_font(14.0),
        fg,
    );
    resp
}

/// A small picture of the app in `theme`, like Modrinth's theme picker.
fn themes_dir() -> PathBuf {
    uniloader_core::paths::data_dir().join("themes")
}

/// One line on what a saved look holds.
fn describe_look(s: &uniloader_core::instance::VisualStyle) -> String {
    use uniloader_core::instance::LogoStyle;
    let theme = match s.theme {
        Theme::Dark => "Dark",
        Theme::Light => "Light",
        Theme::Oled => "OLED",
    };
    let logo = match s.logo {
        LogoStyle::Complex => "complex logo",
        LogoStyle::Simple => "simple logo",
        LogoStyle::Custom => "own logo",
    };
    let bg = match s.background.as_ref().and_then(|p| p.file_name()) {
        Some(n) => format!(", background {}", n.to_string_lossy()),
        None => String::new(),
    };
    format!("{theme}, {logo}{bg}")
}

/// Mini mock-up of the app in a saved look.
fn theme_preview(ui: &mut egui::Ui, s: &uniloader_core::instance::VisualStyle, logo: &egui::TextureHandle, w: f32) {
    let p = t::palette_for(s.theme);
    let c = |v: Option<[u8; 3]>| v.map(|[r, g, b]| Color32::from_rgb(r, g, b));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 112.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let tint = |base: Color32| match c(s.tint) {
        Some(t) => t::mix(base, t, 0.14),
        None => base,
    };
    painter.rect_filled(rect, CornerRadius::same(10), tint(p.chrome));
    // Tint gradient wash.
    if let Some(t2) = c(s.tint2) {
        let t1 = c(s.tint).unwrap_or(p.chrome);
        let a = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 70);
        gradient_rect(&painter, rect.shrink(1.0), a(t1), a(t2));
    }
    if s.background.is_some() {
        // Stripes stand in for the background picture.
        let a = (s.background_opacity.clamp(0.0, 1.0) * 60.0) as u8;
        for i in 0..8 {
            let x = rect.left() + i as f32 * w / 7.0;
            painter.line_segment(
                [egui::pos2(x, rect.bottom()), egui::pos2(x + 40.0, rect.top())],
                Stroke::new(10.0, Color32::from_white_alpha(a)),
            );
        }
    }
    let side = egui::Rect::from_min_size(rect.min, Vec2::new(30.0, rect.height()));
    painter.image(
        logo.id(),
        egui::Rect::from_center_size(egui::pos2(side.center().x, rect.top() + 16.0), Vec2::splat(20.0)),
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let accent = c(s.accent).unwrap_or(p.brand);
    for i in 0..3 {
        painter.circle_filled(
            egui::pos2(side.center().x, rect.top() + 42.0 + i as f32 * 16.0),
            4.0,
            if i == 0 { accent } else { p.button },
        );
    }
    let sheet = egui::Rect::from_min_max(rect.min + Vec2::new(30.0, 14.0), rect.max);
    let sheet_fill = tint(p.page);
    let sheet_fill = if s.background.is_some() { sheet_fill.gamma_multiply(0.8) } else { sheet_fill };
    painter.rect_filled(sheet, CornerRadius { nw: 8, ne: 0, sw: 0, se: 10 }, sheet_fill);
    let card = egui::Rect::from_min_size(sheet.min + Vec2::new(10.0, 10.0), Vec2::new(sheet.width() - 20.0, 30.0));
    painter.rect_filled(card, CornerRadius::same(6), tint(p.raised));
    painter.rect_filled(
        egui::Rect::from_min_size(card.min + Vec2::new(30.0, 8.0), Vec2::new(60.0, 6.0)),
        CornerRadius::same(3),
        p.heading,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(card.min + Vec2::new(30.0, 18.0), Vec2::new(40.0, 5.0)),
        CornerRadius::same(3),
        p.secondary,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(card.min + Vec2::new(6.0, 6.0), Vec2::splat(18.0)),
        CornerRadius::same(4),
        p.button,
    );
    // Accent (or its gradient) as a play button.
    let button =
        egui::Rect::from_min_size(egui::pos2(sheet.left() + 10.0, card.bottom() + 12.0), Vec2::new(90.0, 22.0));
    match c(s.accent2) {
        Some(a2) => gradient_rect(&painter, button, accent, a2),
        None => {
            painter.rect_filled(button, CornerRadius::same(6), accent);
        }
    }
}

/// Left-to-right gradient fill.
fn gradient_rect(painter: &egui::Painter, r: egui::Rect, a: Color32, b: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), a);
    mesh.colored_vertex(r.right_top(), b);
    mesh.colored_vertex(r.right_bottom(), b);
    mesh.colored_vertex(r.left_bottom(), a);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

fn theme_card(ui: &mut egui::Ui, theme: Theme, name: &str, selected: bool) -> egui::Response {
    let p = t::palette_for(theme);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(168.0, 150.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let border = if selected {
        t::BRAND()
    } else if resp.hovered() {
        t::BUTTON_HOVER()
    } else {
        t::DIVIDER()
    };
    ui.painter().rect(rect, CornerRadius::same(14), t::PAGE(), Stroke::new(2.0, border), egui::StrokeKind::Inside);
    let pv = egui::Rect::from_min_size(rect.min + Vec2::new(10.0, 10.0), Vec2::new(rect.width() - 20.0, 96.0));
    let painter = ui.painter();
    painter.rect_filled(pv, CornerRadius::same(10), p.chrome);
    let sheet = egui::Rect::from_min_max(pv.min + Vec2::new(22.0, 14.0), pv.max);
    painter.rect_filled(sheet, CornerRadius { nw: 8, ne: 0, sw: 0, se: 10 }, p.page);
    for i in 0..3 {
        painter.circle_filled(
            egui::pos2(pv.left() + 11.0, pv.top() + 22.0 + i as f32 * 16.0),
            4.0,
            if i == 0 { t::accent_or(p.brand) } else { p.button },
        );
    }
    let card = egui::Rect::from_min_size(sheet.min + Vec2::new(10.0, 10.0), Vec2::new(sheet.width() - 20.0, 30.0));
    painter.rect_filled(card, CornerRadius::same(6), p.raised);
    painter.rect_filled(
        egui::Rect::from_min_size(card.min + Vec2::new(6.0, 6.0), Vec2::splat(18.0)),
        CornerRadius::same(4),
        p.button,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(card.min + Vec2::new(30.0, 8.0), Vec2::new(50.0, 6.0)),
        CornerRadius::same(3),
        p.heading,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(card.min + Vec2::new(30.0, 18.0), Vec2::new(36.0, 5.0)),
        CornerRadius::same(3),
        p.secondary,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(sheet.min + Vec2::new(10.0, 48.0), Vec2::new(44.0, 14.0)),
        CornerRadius::same(5),
        t::accent_or(p.brand),
    );
    // Radio and name.
    let c = egui::pos2(rect.left() + 22.0, rect.bottom() - 22.0);
    painter.circle_stroke(c, 7.0, Stroke::new(2.0, if selected { t::BRAND() } else { t::SECONDARY() }));
    if selected {
        painter.circle_filled(c, 3.5, t::BRAND());
    }
    painter.text(egui::pos2(c.x + 16.0, c.y), egui::Align2::LEFT_CENTER, name, t::bold_font(14.0), t::HEADING());
    resp
}

fn settings_privacy(ui: &mut egui::Ui) {
    ui.label(t::bold("Privacy", 16.0));
    ui.add_space(8.0);
    for line in [
        "UniLoader has no ads, no telemetry and no analytics. Nothing is collected or sent about you.",
        "It only talks to Modrinth, CurseForge (with your own key), Mojang and Microsoft, to search, download and sign in.",
        "Your Microsoft sign-in is stored on this PC only.",
    ] {
        ui.horizontal_top(|ui| {
            t::inline_glyph(ui, Glyph::Check, 16.0, t::BRAND());
            ui.label(RichText::new(line).color(t::TEXT()));
        });
        ui.add_space(6.0);
    }
}

fn os_label() -> String {
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        o => o,
    };
    format!("{os} · {}", std::env::consts::ARCH)
}

fn human_bytes(n: u64) -> String {
    let n = n as f64;
    if n >= 1e9 {
        format!("{:.1} GB", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.0} MB", n / 1e6)
    } else {
        format!("{:.0} KB", n / 1e3)
    }
}

fn dir_size(dir: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(ft) if ft.is_dir() => dir_size(&e.path()),
            Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
            Err(_) => 0,
        })
        .sum()
}

/// A pasted API key without surrounding spaces, quotes or line breaks.
/// Text on the system clipboard (Windows only; elsewhere use Ctrl+V).
fn clipboard_text() -> Option<String> {
    #[cfg(windows)]
    {
        let s = arboard::Clipboard::new().ok()?.get_text().ok()?;
        let s = s.trim().to_string();
        (!s.is_empty()).then_some(s)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn clean_key(k: &str) -> String {
    k.trim().trim_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace()).to_string()
}

/// "#1BD96A" or "1bd96a" -> [r, g, b].
fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

enum SignInWindow {
    Done(String),
    Closed,
    Unavailable,
}

/// Open the sign-in window (a second copy of this program with
/// `--sign-in`) and wait for the redirect URL it prints.
fn sign_in_window(url: &str) -> SignInWindow {
    if !cfg!(windows) {
        return SignInWindow::Unavailable;
    }
    let Ok(exe) = std::env::current_exe() else { return SignInWindow::Unavailable };
    let out = std::process::Command::new(exe)
        .args(["--sign-in", url, auth::REDIRECT_URI])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.code() == Some(0) => {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if s.starts_with(auth::REDIRECT_URI) {
                SignInWindow::Done(s)
            } else {
                SignInWindow::Unavailable
            }
        }
        Ok(o) if o.status.code() == Some(2) => SignInWindow::Closed,
        _ => SignInWindow::Unavailable,
    }
}

fn colors_of(p: &uniloader_core::instance::Prefs) -> t::Colors {
    t::Colors { accent: p.accent, accent2: p.accent2, tint: p.tint, tint2: p.tint2 }
}
