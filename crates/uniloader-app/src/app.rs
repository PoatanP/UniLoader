use std::collections::HashSet;
use std::path::PathBuf;

use egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use uniloader_core::catalog::{self, Hit, Kind, Query, Source, Update};
use uniloader_core::curseforge::{instance_import, manifest};
use uniloader_core::instance::{Instance, Library, ModSource, Origin};
use uniloader_core::launch::auth::{self, Accounts, DeviceCode};
use uniloader_core::launch::{self as launcher, version::GameRoot};
use uniloader_core::loader::{Loader, LoaderKind};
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
    Settings,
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
enum SettingsTab {
    Account,
    CurseForge,
    Defaults,
    Storage,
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
    page: u32,
    searched: bool,
    /// Kind the current results were searched for.
    results_kind: Kind,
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
    settings_key: String,
    settings_client_id: String,
    settings_memory: u32,
    instances_root: PathBuf,
    accounts: Accounts,
    device_code: Option<DeviceCode>,
    running_games: usize,
    metadata_fetched: HashSet<PathBuf>,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        t::apply(ctx);
        let mut notices = Vec::new();
        let library = Library::open_default().unwrap_or_else(|e| {
            notices.push(Notice { text: format!("Couldn't read the library file: {e}"), error: true, links: vec![] });
            Library::default()
        });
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
                page: 0,
                searched: false,
                results_kind: Kind::Mod,
            },
            jobs: Jobs::new(),
            icons: Icons::new(ctx),
            notices,
            updates: None,
            mod_filter: String::new(),
            mod_view: ModFilter::All,
            lib_filter: String::new(),
            lib_tab: LibTab::All,
            settings_tab: SettingsTab::Account,
            home_packs: Vec::new(),
            home_requested: false,
            cf_import: None,
            new_instance: None,
            mc_versions: Vec::new(),
            settings_key,
            settings_client_id,
            settings_memory,
            instances_root: paths::default_instances_dir(),
            accounts: Accounts::load(),
            device_code: None,
            running_games: 0,
            metadata_fetched: HashSet::new(),
        };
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
        self.notices.push(Notice { text: text.into(), error: false, links: vec![] });
    }

    fn error(&mut self, text: impl Into<String>) {
        self.notices.push(Notice { text: text.into(), error: true, links: vec![] });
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
                let mut added = 0;
                for d in dirs {
                    if self.library.add(d) {
                        added += 1;
                    }
                }
                self.save_library();
                self.reload();
                self.view = View::Library;
                self.info(format!(
                    "Imported {added} CurseForge instance(s) ({n} found). Your files stayed where they were."
                ));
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
            Outcome::Versions(v) => self.mc_versions = v,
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
            Outcome::Launched { name } => {
                self.running_games += 1;
                self.info(format!("{name} is starting."));
            }
            Outcome::GameExited { name, code, log } => {
                self.running_games = self.running_games.saturating_sub(1);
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
            Outcome::Info(s) => self.info(s),
            Outcome::Error(s) => {
                if self.device_code.is_some() && s.contains("sign") {
                    self.device_code = None;
                }
                self.error(s)
            }
        }
    }

    fn play(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(client_id) = self.library.msa_client_id.clone().filter(|c| !c.trim().is_empty()) else {
            self.error("Set up Microsoft sign-in in Settings before playing.");
            self.view = View::Settings;
            self.settings_tab = SettingsTab::Account;
            return;
        };
        let Some(acc) = self.accounts.active().cloned() else {
            self.error("Sign in with your Microsoft account in Settings before playing.");
            self.view = View::Settings;
            self.settings_tab = SettingsTab::Account;
            return;
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).ok();
        self.instances[idx].meta.last_played = now;
        let _ = self.instances[idx].save();
        let inst = self.instances[idx].clone();
        let memory = self.library.default_memory_mb.unwrap_or(4096);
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
            };
            let progress = |s: String| r.progress(s);
            match launcher::launch(&inst, &opts, &progress) {
                Ok(mut child) => {
                    let later = r.later();
                    let name = inst.meta.name.clone();
                    let log = inst.dir.join("logs").join("uniloader-launch.log");
                    std::thread::spawn(move || {
                        let code = child.wait().ok().and_then(|s| s.code());
                        later.send(Outcome::GameExited { name, code, log });
                    });
                    Outcome::Launched { name: inst.meta.name.clone() }
                }
                Err(e) => Outcome::Error(format!("Couldn't start {}: {e}", inst.meta.name)),
            }
        });
    }

    fn run_search(&mut self, ctx: &egui::Context, append: bool) {
        if !append {
            self.browse.page = 0;
        }
        let inst = self.selected_instance().filter(|_| self.browse.match_instance);
        let q = Query {
            text: self.browse.text.trim().to_string(),
            kind: self.browse.kind,
            game_version: inst.map(|i| i.meta.minecraft_version.clone()).filter(|_| self.browse.kind == Kind::Mod),
            loader: inst
                .map(|i| i.meta.loader.kind)
                .filter(|k| *k != LoaderKind::Vanilla && self.browse.kind == Kind::Mod),
            page: self.browse.page,
            page_size: 20,
            curseforge: self.browse.curseforge,
            modrinth: self.browse.modrinth,
        };
        self.browse.results_kind = self.browse.kind;
        self.browse.searched = true;
        let key = self.cf_key();
        self.jobs.spawn(ctx, "Searching…", move |_| Outcome::Search {
            result: catalog::search(&q, key.as_deref()),
            append,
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
            self.error("Create or import an instance first, then install mods into it.");
            return;
        };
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
                let already = self.library.instance_dirs.contains(&d);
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
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(12), t::BRAND);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "U", t::bold_font(21.0), t::ON_BRAND);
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
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, t::DIVIDER));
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
            if t::nav_button(ui, Glyph::Gear, self.view == View::Settings, "Settings").clicked() {
                self.view = View::Settings;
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
            if r.clicked() {
                self.view = View::Settings;
                self.settings_tab = SettingsTab::Account;
            }
        });
    }

    fn ui_topbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let crumb = |ui: &mut egui::Ui, text: &str, link: bool| {
                let rt =
                    RichText::new(text).font(t::bold_font(14.0)).color(if link { t::SECONDARY } else { t::HEADING });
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
                    ui.label(RichText::new("›").color(t::FAINT));
                    let name = self.selected_instance().map(|i| i.meta.name.clone()).unwrap_or_default();
                    crumb(ui, &name, false);
                }
                View::Browse => {
                    crumb(ui, "Discover content", false);
                }
                View::Settings => {
                    crumb(ui, "Settings", false);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dot = |ui: &mut egui::Ui, color: Color32| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, color);
                };
                if let Some(s) = &self.jobs.status {
                    ui.label(RichText::new(s).color(t::TEXT));
                    ui.spinner();
                } else if self.running_games > 0 {
                    let text = if self.running_games == 1 {
                        "Minecraft is running".to_string()
                    } else {
                        format!("{} instances running", self.running_games)
                    };
                    ui.label(RichText::new(text).color(t::HEADING));
                    dot(ui, t::BRAND);
                } else {
                    ui.label(RichText::new("No instances running").color(t::SECONDARY));
                    dot(ui, t::FAINT);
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
            let bar = if n.error { t::RED } else { t::BRAND };
            let r = egui::Frame::new()
                .fill(t::RAISED)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin { left: 20, right: 12, top: 10, bottom: 10 })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 30.0;
                        ui.add_sized([w, 0.0], egui::Label::new(RichText::new(&n.text).color(t::HEADING)).wrap());
                        if ui
                            .add(egui::Button::new(RichText::new("✕").color(t::SECONDARY)).frame(false))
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
                    kind: Kind::Modpack,
                    game_version: None,
                    loader: None,
                    page: 0,
                    page_size: 9,
                    curseforge: key.is_some(),
                    modrinth: true,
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
                        "Bring in your CurseForge instances, or create a new one. Your files stay where they are.",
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
                        if resp.hovered() { t::BUTTON } else { t::RAISED },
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
                        t::HEADING,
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
                        t::SECONDARY,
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
                ui.label(RichText::new("Loading popular modpacks…").color(t::SECONDARY));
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
                                                RichText::new(format!("by {}", h.author)).color(t::SECONDARY),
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
        let mut import_file = false;
        let mut new_inst = false;
        let busy = self.jobs.busy();
        let mut play = None;
        let mut open = None;
        Self::page(ui, |ui| {
            self.ui_notices(ui);
            ui.horizontal(|ui| {
                ui.label(t::heading("Library", 30.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if t::primary(ui, "+ Create instance", 38.0, true).clicked() {
                        new_inst = true;
                    }
                    let imp = ui.add(
                        egui::Button::new(RichText::new("Import").color(t::HEADING).font(t::bold_font(14.0)))
                            .min_size(Vec2::new(0.0, 38.0)),
                    );
                    egui::Popup::menu(&imp).show(|ui| {
                        ui.set_min_width(240.0);
                        if ui.button("CurseForge instances…").clicked() {
                            import_cf = true;
                        }
                        if ui.button("Modpack file (.zip / .mrpack)…").clicked() {
                            import_file = true;
                        }
                    });
                });
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let all = self.instances.len();
                let downloaded = self.instances.iter().filter(|i| is_downloaded(i)).count();
                t::tabs(
                    ui,
                    &mut self.lib_tab,
                    &[
                        (LibTab::All, format!("All instances  {all}")),
                        (LibTab::Downloaded, format!("Downloaded  {downloaded}")),
                        (LibTab::Custom, format!("Custom  {}", all - downloaded)),
                    ],
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    t::search_box(ui, &mut self.lib_filter, "Search instances…", 260.0);
                });
            });
            ui.add_space(16.0);

            if self.instances.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(t::bold("No instances yet", 20.0));
                    ui.label(
                        RichText::new("Import your CurseForge instances, or install a modpack.").color(t::SECONDARY),
                    );
                    ui.add_space(10.0);
                    if t::primary(ui, "Import from CurseForge", 40.0, true).clicked() {
                        import_cf = true;
                    }
                });
                return;
            }

            let filter = self.lib_filter.to_lowercase();
            let tab = self.lib_tab;
            let items: Vec<usize> = (0..self.instances.len())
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
            let gap = 12.0;
            let cols = ((ui.available_width() + gap) / (280.0 + gap)).floor().max(1.0) as usize;
            let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
            for row in items.chunks(cols) {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &i in row {
                        let inst = &self.instances[i];
                        let icon = self.icons.get(inst.meta.icon_url.as_deref());
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 88.0), egui::Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let hovered = resp.hovered();
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(16),
                            if hovered { t::BUTTON } else { t::RAISED },
                        );
                        let tile = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 12.0), Vec2::splat(64.0));
                        t::paint_tile(ui, tile, &inst.meta.name, icon.as_ref());
                        let x = tile.right() + 14.0;
                        let text_w = rect.right() - x - if hovered { 60.0 } else { 14.0 };
                        paint_line(
                            ui,
                            egui::pos2(x, rect.top() + 16.0),
                            &inst.meta.name,
                            t::bold_font(15.0),
                            t::HEADING,
                            text_w,
                        );
                        paint_line(
                            ui,
                            egui::pos2(x, rect.top() + 39.0),
                            &instance_kind(inst),
                            egui::FontId::proportional(13.0),
                            t::TEXT,
                            text_w,
                        );
                        let mods = match inst.meta.mods.len() {
                            0 => "No mods".to_string(),
                            1 => "1 mod".to_string(),
                            n => format!("{n} mods"),
                        };
                        paint_line(
                            ui,
                            egui::pos2(x, rect.top() + 59.0),
                            &mods,
                            egui::FontId::proportional(12.0),
                            t::FAINT,
                            text_w,
                        );
                        if hovered && !busy {
                            let c = egui::pos2(rect.right() - 34.0, rect.center().y);
                            let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.distance(c) <= 20.0);
                            t::play_overlay(ui, c, 20.0, over);
                            if resp.clicked() && over {
                                play = Some(i);
                                continue;
                            }
                        }
                        if resp.clicked() {
                            open = Some(i);
                        }
                    }
                });
                ui.add_space(gap);
            }
        });
        if import_cf {
            self.open_cf_import(None);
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
                    ui.label(RichText::new(instance_kind(&inst)).size(15.0).color(t::TEXT));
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
                                t::CF_COLOR,
                                t::CF_BG,
                            ),
                            Origin::CurseForgeInstance { .. } => t::badge(ui, "From CurseForge", t::CF_COLOR, t::CF_BG),
                            Origin::ModrinthPack { .. } => t::badge(ui, "Modrinth pack", t::BRAND, t::BRAND_BG),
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
                            .button(RichText::new("Remove from library").color(t::RED))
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
                        if t::tinted(ui, &label, t::BRAND, t::BRAND_BG, !busy).clicked() {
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
                        RichText::new("Use Add content to find mods on Modrinth and CurseForge.").color(t::SECONDARY),
                    );
                });
                return;
            }
            egui::Frame::new().fill(t::RAISED).corner_radius(CornerRadius::same(16)).show(ui, |ui| {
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
                    t::SECONDARY,
                );
                ui.painter().text(
                    egui::pos2(hr.right() - actions_w - file_col, hr.center().y),
                    egui::Align2::LEFT_CENTER,
                    "File",
                    hf.clone(),
                    t::SECONDARY,
                );
                ui.painter().text(
                    egui::pos2(hr.right() - 20.0, hr.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "Actions",
                    hf,
                    t::SECONDARY,
                );
                ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0, t::DIVIDER));
                if rows.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("Nothing matches.").color(t::SECONDARY)));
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
                                    t::BUTTON,
                                );
                            }
                            if range.start + n != last {
                                ui.painter().hline(
                                    rect.shrink2(Vec2::new(20.0, 0.0)).x_range(),
                                    rect.bottom(),
                                    Stroke::new(1.0, t::DIVIDER),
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
                                fade(t::HEADING),
                                name_w,
                            );
                            let (src, color) = match m.source {
                                ModSource::CurseForge { .. } => ("CurseForge", t::CF_COLOR),
                                ModSource::Modrinth { .. } => ("Modrinth", t::BRAND),
                                ModSource::Local => ("Added by hand", t::SECONDARY),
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
                                fade(t::SECONDARY),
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
                                    t::tinted(ui, "Update", t::BRAND, t::BRAND_BG, !busy)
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
                    ui.label(RichText::new(inst.dir.display().to_string()).color(t::SECONDARY).monospace());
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
        let is_pack = self.browse.results_kind == Kind::Modpack;
        let mut load_more = false;

        Self::page(ui, |ui| {
            self.ui_notices(ui);
            ui.label(t::heading("Discover content", 30.0));
            ui.add_space(12.0);
            if t::segmented(ui, &mut self.browse.kind, &[(Kind::Mod, "Mods"), (Kind::Modpack, "Modpacks")]) {
                search = true;
            }
            ui.add_space(16.0);
            ui.horizontal_top(|ui| {
                // Filter sidebar.
                let side_w = 260.0;
                ui.allocate_ui_with_layout(Vec2::new(side_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(side_w);
                    if self.browse.kind == Kind::Mod && !self.instances.is_empty() {
                        t::card(ui, |ui| {
                            ui.set_width(side_w - 32.0);
                            ui.label(t::bold("Installing to", 15.0));
                            let label = |i: &Instance| i.meta.name.clone();
                            let current = self.selected_instance().map(label).unwrap_or_default();
                            let mut pick = None;
                            egui::ComboBox::from_id_salt("target").selected_text(current).width(side_w - 32.0).show_ui(
                                ui,
                                |ui| {
                                    for (i, inst) in self.instances.iter().enumerate() {
                                        if ui.selectable_label(self.selected == Some(i), label(inst)).clicked() {
                                            pick = Some(i);
                                        }
                                    }
                                },
                            );
                            if let Some(i) = pick {
                                self.selected = Some(i);
                                search = true;
                            }
                            if let Some(inst) = self.selected_instance() {
                                ui.label(RichText::new(instance_kind(inst)).color(t::SECONDARY).size(13.0));
                            }
                            if ui.checkbox(&mut self.browse.match_instance, "Only compatible mods").changed() {
                                search = true;
                            }
                        });
                        ui.add_space(10.0);
                    }
                    t::card(ui, |ui| {
                        ui.set_width(side_w - 32.0);
                        ui.label(t::bold("Sources", 15.0));
                        if ui.checkbox(&mut self.browse.modrinth, "Modrinth").changed() {
                            search = true;
                        }
                        if ui.checkbox(&mut self.browse.curseforge, "CurseForge").changed() {
                            search = true;
                        }
                        if self.browse.curseforge && self.cf_key().is_none() {
                            ui.label(
                                RichText::new("Add a CurseForge API key in Settings to include CurseForge.")
                                    .color(t::FAINT)
                                    .size(12.0),
                            );
                        }
                    });
                });
                ui.add_space(8.0);

                // Results.
                ui.vertical(|ui| {
                    let w = ui.available_width();
                    let hint = if self.browse.kind == Kind::Mod { "Search mods…" } else { "Search modpacks…" };
                    let r = t::search_box(ui, &mut self.browse.text, hint, w);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        search = true;
                    }
                    ui.add_space(4.0);
                    if self.browse.total > 0 {
                        ui.label(
                            RichText::new(format!("{} results", t::human(self.browse.total)))
                                .color(t::SECONDARY)
                                .size(13.0),
                        );
                    }
                    if self.browse.hits.is_empty() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(if busy { "Searching…" } else { "No results" }).color(t::SECONDARY));
                        });
                    }
                    for (i, h) in self.browse.hits.iter().enumerate() {
                        let icon = self.icons.get(h.icon_url.as_deref());
                        t::card(ui, |ui| {
                            ui.set_width(w - 32.0);
                            ui.horizontal_top(|ui| {
                                t::tile(ui, 96.0, &h.title, icon.as_ref());
                                ui.add_space(6.0);
                                let right_w = 150.0;
                                let text_w = (ui.available_width() - right_w).max(120.0);
                                ui.vertical(|ui| {
                                    ui.set_width(text_w);
                                    ui.spacing_mut().item_spacing.y = 4.0;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let title = egui::Label::new(t::bold(&h.title, 18.0))
                                            .truncate()
                                            .sense(egui::Sense::click());
                                        if ui.add(title).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                            let _ = open::that(&h.page_url);
                                        }
                                        ui.label(RichText::new(format!("by {}", h.author)).color(t::SECONDARY));
                                    });
                                    summary(ui, &h.summary, 2);
                                    ui.horizontal(|ui| {
                                        source_tag(ui, h.source);
                                    });
                                });
                                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                                    ui.horizontal(|ui| {
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            downloads(ui, h.downloads);
                                        });
                                    });
                                    ui.add_space(14.0);
                                    let have = !is_pack && installed.contains(&h.id);
                                    if have {
                                        t::tinted(ui, "Installed", t::BRAND, t::BRAND_BG, false);
                                    } else if t::primary(
                                        ui,
                                        if is_pack { "Install pack" } else { "Install" },
                                        36.0,
                                        !busy,
                                    )
                                    .clicked()
                                    {
                                        install = Some(i);
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                    if (self.browse.hits.len() as u64) < self.browse.total && !busy && !self.browse.hits.is_empty() {
                        ui.add_space(6.0);
                        ui.vertical_centered(|ui| {
                            if t::secondary(ui, "Load more", true).clicked() {
                                load_more = true;
                            }
                        });
                    }
                });
            });
        });
        if search || !self.browse.searched {
            self.run_search(&ctx, false);
        } else if load_more {
            self.browse.page += 1;
            self.run_search(&ctx, true);
        }
        if let Some(i) = install {
            let hit = self.browse.hits[i].clone();
            let kind = self.browse.results_kind;
            self.install_hit(&ctx, hit, kind);
        }
    }

    // ------------------------------------------------------------ settings

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        Self::page(ui, |ui| {
            self.ui_notices(ui);
            ui.label(t::heading("Settings", 30.0));
            ui.add_space(16.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(210.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(210.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (tab, label) in [
                        (SettingsTab::Account, "Account"),
                        (SettingsTab::CurseForge, "CurseForge"),
                        (SettingsTab::Defaults, "Default instance options"),
                        (SettingsTab::Storage, "Storage"),
                    ] {
                        let sel = self.settings_tab == tab;
                        let b = egui::Button::new(RichText::new(label).font(t::bold_font(14.0)).color(if sel {
                            t::BRAND
                        } else {
                            t::TEXT
                        }))
                        .fill(if sel { t::BRAND_BG } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(12))
                        .min_size(Vec2::new(210.0, 38.0));
                        if ui.add(b.wrap_mode(egui::TextWrapMode::Truncate)).clicked() {
                            self.settings_tab = tab;
                        }
                    }
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.set_max_width(680.0);
                    match self.settings_tab {
                        SettingsTab::Account => self.settings_account(ui, &ctx),
                        SettingsTab::CurseForge => self.settings_curseforge(ui),
                        SettingsTab::Defaults => self.settings_defaults(ui),
                        SettingsTab::Storage => self.settings_storage(ui),
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "UniLoader {} · no ads, no accounts, no tracking.",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .color(t::FAINT),
                    );
                });
            });
        });
    }

    fn settings_account(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Microsoft account", "Needed to play. Your sign-in stays on this PC.", |ui| {
            match self.accounts.active().map(|a| (a.name.clone(), a.uuid.clone())) {
                Some((name, uuid)) => {
                    ui.horizontal(|ui| {
                        t::tile(ui, 40.0, &name, None);
                        ui.label(t::bold(&name, 15.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if t::secondary(ui, "Sign out", true).clicked() {
                                self.accounts.remove(&uuid);
                                let _ = self.accounts.save();
                            }
                        });
                    });
                }
                None => {
                    ui.label(RichText::new("Not signed in.").color(t::SECONDARY));
                }
            }
            ui.add_space(6.0);
            ui.label(t::bold("Azure app id", 14.0));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings_client_id)
                        .desired_width(360.0)
                        .margin(Margin::symmetric(12, 9)),
                );
                if t::secondary(ui, "Save", true).clicked() {
                    let c = self.settings_client_id.trim().to_string();
                    self.library.msa_client_id = (!c.is_empty()).then_some(c);
                    self.save_library();
                }
            });
            ui.label(
                RichText::new(
                    "Microsoft only lets approved apps sign in to Minecraft. The README explains how to get an id.",
                )
                .color(t::FAINT)
                .size(12.0),
            );
            ui.add_space(6.0);
            if let Some(dc) = &self.device_code {
                t::card_with(ui, t::BRAND_BG, |ui| {
                    ui.label(RichText::new("In the browser window that opened, enter this code:").color(t::HEADING));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&dc.user_code).monospace().size(24.0).strong().color(t::BRAND));
                        if t::secondary(ui, "Copy", true).clicked() {
                            ui.ctx().copy_text(dc.user_code.clone());
                        }
                    });
                    ui.hyperlink(&dc.verification_uri);
                    ui.label(RichText::new("Waiting for you to finish signing in…").color(t::TEXT));
                });
            } else if t::primary(ui, "Sign in with Microsoft", 38.0, !self.settings_client_id.trim().is_empty())
                .clicked()
            {
                let client_id = self.settings_client_id.trim().to_string();
                self.library.msa_client_id = Some(client_id.clone());
                self.save_library();
                self.jobs.spawn_quiet(ctx, move |r| {
                    let dc = match auth::start_device_code(&client_id) {
                        Ok(dc) => dc,
                        Err(e) => return Outcome::Error(format!("Microsoft sign-in failed: {e}")),
                    };
                    r.send(Outcome::DeviceCode(dc.clone()));
                    match auth::finish_device_code(&client_id, &dc) {
                        Ok(acc) => Outcome::SignedIn(acc),
                        Err(e) => Outcome::Error(format!("Microsoft sign-in failed: {e}")),
                    }
                });
            }
        });
    }

    fn settings_curseforge(&mut self, ui: &mut egui::Ui) {
        section(
            ui,
            "CurseForge API key",
            "Lets UniLoader search and download from CurseForge. Modrinth needs nothing.",
            |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings_key)
                            .password(true)
                            .hint_text("API key")
                            .desired_width(360.0)
                            .margin(Margin::symmetric(12, 9)),
                    );
                    if t::secondary(ui, "Save", true).clicked() {
                        let k = self.settings_key.trim().to_string();
                        self.library.curseforge_api_key = (!k.is_empty()).then_some(k);
                        self.save_library();
                        self.home_requested = false;
                        self.metadata_fetched.clear();
                        self.info("CurseForge key saved.");
                    }
                });
                if ui.link("Get a free key at console.curseforge.com").clicked() {
                    let _ = open::that("https://console.curseforge.com/");
                }
            },
        );
    }

    fn settings_defaults(&mut self, ui: &mut egui::Ui) {
        section(ui, "Memory", "Used by instances that don't set their own.", |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut self.settings_memory, 1024..=32768).step_by(512.0).suffix(" MB"));
                if t::secondary(ui, "Save", true).clicked() {
                    self.library.default_memory_mb = Some(self.settings_memory);
                    self.save_library();
                }
            });
        });
    }

    fn settings_storage(&mut self, ui: &mut egui::Ui) {
        section(ui, "Storage", "Where new instances and shared game files go.", |ui| {
            for (label, dir) in
                [("Instances", self.instances_root.clone()), ("Game files and Java", paths::game_root_dir())]
            {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(t::bold(label, 14.0));
                        ui.label(RichText::new(dir.display().to_string()).monospace().color(t::SECONDARY));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if t::secondary(ui, "Open", true).clicked() {
                            let _ = std::fs::create_dir_all(&dir);
                            let _ = open::that(&dir);
                        }
                    });
                });
                ui.add_space(4.0);
            }
        });
    }

    fn open_new_instance(&mut self, ctx: &egui::Context) {
        self.new_instance = Some(NewInstance {
            name: String::new(),
            mc: String::new(),
            loader: LoaderKind::Fabric,
            loader_version: String::new(),
        });
        if self.mc_versions.is_empty() {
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
                ui.label(RichText::new("Name").color(t::TEXT));
                ui.add(
                    egui::TextEdit::singleline(&mut ni.name)
                        .hint_text("My instance")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 8)),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Minecraft version").color(t::TEXT));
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
                ui.label(RichText::new("Mod loader").color(t::TEXT));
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
                    ui.label(RichText::new("Loader version").color(t::TEXT));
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
                    .color(t::TEXT),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let text = if imp.root.as_os_str().is_empty() {
                        "No Instances folder found".into()
                    } else {
                        imp.root.display().to_string()
                    };
                    ui.label(RichText::new(text).monospace().color(t::SECONDARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if t::secondary(ui, "Choose folder…", true).clicked() {
                            choose = true;
                        }
                    });
                });
                ui.add_space(6.0);
                egui::Frame::new()
                    .stroke(Stroke::new(1.0, t::DIVIDER))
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
                                    .color(t::SECONDARY),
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
                    match instance_import::adopt(d) {
                        Ok(mut inst) => {
                            catalog::fetch_metadata(&mut inst, key.as_deref());
                            ok.push(d.clone())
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

fn section(ui: &mut egui::Ui, title: &str, subtitle: &str, add: impl FnOnce(&mut egui::Ui)) {
    t::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(t::bold(title, 17.0));
        if !subtitle.is_empty() {
            ui.label(RichText::new(subtitle).color(t::SECONDARY));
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
        egui::TextFormat { font_id: egui::FontId::proportional(14.0), color: t::TEXT, ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: ui.available_width(),
        max_rows: rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, t::TEXT);
}

fn source_tag(ui: &mut egui::Ui, source: Source) {
    match source {
        Source::Modrinth => t::badge(ui, "Modrinth", t::BRAND, t::BRAND_BG),
        Source::CurseForge => t::badge(ui, "CurseForge", t::CF_COLOR, t::CF_BG),
    }
}

fn downloads(ui: &mut egui::Ui, n: u64) {
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.label(RichText::new(format!("{} downloads", t::human(n))).color(t::TEXT));
    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
    t::glyph(ui, r, Glyph::Download, t::SECONDARY);
}

/// "Fabric 0.16.5 · Minecraft 1.20.1"
fn instance_kind(inst: &Instance) -> String {
    format!("{}  ·  Minecraft {}", inst.meta.loader.label(), inst.meta.minecraft_version)
}

fn is_downloaded(inst: &Instance) -> bool {
    matches!(inst.meta.origin, Origin::CurseForgePack { .. } | Origin::ModrinthPack { .. })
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
        self.cf_import = None;
        self.view = match view {
            "home" => View::Home,
            "instance" => View::Instance,
            "browse" => View::Browse,
            "settings" => View::Settings,
            _ => View::Library,
        };
        self.metadata_fetched.extend(self.instances.iter().map(|i| i.dir.clone()));
        if view == "instance" {
            self.selected = Some(0);
        }
        if view == "settings" {
            self.settings_tab = SettingsTab::CurseForge;
        }
        self.home_requested = true;
        self.home_packs = hits.iter().take(6).cloned().collect();
        self.browse.hits = hits;
        self.browse.total = 200;
        self.browse.searched = true;
        self.browse.text = "storage".into();
    }

    /// Draw one frame.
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

        egui::Panel::left("nav")
            .exact_size(68.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(t::CHROME))
            .show(ui, |ui| self.ui_nav(ui));
        egui::Panel::top("topbar")
            .exact_size(52.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(t::CHROME).inner_margin(Margin { left: 28, right: 20, top: 0, bottom: 0 }))
            .show(ui, |ui| self.ui_topbar(ui));
        let sheet = egui::Frame::new()
            .fill(t::PAGE)
            .corner_radius(CornerRadius { nw: 16, ne: 0, sw: 0, se: 0 })
            .stroke(Stroke::new(1.0, t::DIVIDER));
        egui::CentralPanel::default().frame(sheet).show(ui, |ui| match self.view {
            View::Home => self.ui_home(ui),
            View::Library => self.ui_library(ui),
            View::Instance => self.ui_instance(ui),
            View::Browse => self.ui_browse(ui),
            View::Settings => self.ui_settings(ui),
        });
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
