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
            view: View::Library,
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
            return;
        };
        let Some(acc) = self.accounts.active().cloned() else {
            self.error("Sign in with your Microsoft account in Settings before playing.");
            self.view = View::Settings;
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

    fn install_hit(&mut self, ctx: &egui::Context, hit: Hit) {
        let key = self.cf_key();
        if self.browse.results_kind == Kind::Modpack {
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
        let missing = inst.meta.mods.iter().any(|m| m.icon_url.is_none() && m.source != ModSource::Local)
            || (inst.meta.icon_url.is_none()
                && matches!(inst.meta.origin, Origin::CurseForgePack { project_id: Some(_), .. }));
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

    fn ui_rail(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(16.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(12), t::ACCENT);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "U",
                egui::FontId::proportional(20.0),
                t::ON_ACCENT,
            );
            ui.add_space(20.0);
            let lib = matches!(self.view, View::Library | View::Instance);
            if t::icon_button(ui, Glyph::Grid, 48.0, lib, "Library").clicked() {
                self.view = View::Library;
            }
            if t::icon_button(ui, Glyph::Search, 48.0, self.view == View::Browse, "Browse mods and modpacks").clicked()
            {
                self.view = View::Browse;
            }
            let bottom = ui.available_height() - 72.0;
            if bottom > 0.0 {
                ui.add_space(bottom);
            }
            if t::icon_button(ui, Glyph::Gear, 48.0, self.view == View::Settings, "Settings").clicked() {
                self.view = View::Settings;
            }
        });
    }

    fn ui_notices(&mut self, ui: &mut egui::Ui) {
        if self.notices.is_empty() {
            return;
        }
        let mut close = None;
        ui.add_space(12.0);
        for (i, n) in self.notices.iter().enumerate() {
            let (fg, bg) = if n.error { (t::ERR, t::ERR_BG) } else { (t::ACCENT, t::ACCENT_BG) };
            egui::Frame::new()
                .fill(bg)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 30.0;
                        ui.add_sized([w, 0.0], egui::Label::new(RichText::new(&n.text).color(fg)).wrap());
                        if ui
                            .add(egui::Button::new(RichText::new("✕").color(fg)).frame(false))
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
            ui.add_space(6.0);
        }
        if let Some(i) = close {
            self.notices.remove(i);
        }
    }

    fn header<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let r = egui::Frame::new()
            .inner_margin(Margin { left: 32, right: 32, top: 18, bottom: 18 })
            .show(ui, |ui| ui.horizontal(|ui| add(ui)).inner)
            .inner;
        let y = ui.min_rect().bottom();
        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t::BORDER));
        r
    }

    fn ui_library(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut import_cf = false;
        let mut import_file = false;
        let mut new_inst = false;
        let count = self.instances.len();
        Self::header(ui, |ui| {
            ui.label(RichText::new("Library").size(22.0).strong());
            ui.label(RichText::new(format!("{count} instance{}", if count == 1 { "" } else { "s" })).color(t::MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if t::primary(ui, "+ New instance", 38.0, true).clicked() {
                    new_inst = true;
                }
                ui.menu_button(RichText::new("Import…"), |ui| {
                    if ui.button("CurseForge instances…").clicked() {
                        import_cf = true;
                        ui.close();
                    }
                    if ui.button("Modpack file (.zip / .mrpack)…").clicked() {
                        import_file = true;
                        ui.close();
                    }
                });
                ui.add(
                    egui::TextEdit::singleline(&mut self.lib_filter)
                        .hint_text("Filter instances")
                        .desired_width(220.0)
                        .margin(Margin::symmetric(10, 8)),
                );
            });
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

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 24 }).show(ui, |ui| {
                self.ui_notices(ui);
                if self.instances.is_empty() {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("No instances yet").size(20.0).strong());
                        ui.label(
                            RichText::new("Bring in your CurseForge instances, or install a modpack from Browse.")
                                .color(t::MUTED),
                        );
                        ui.add_space(12.0);
                        if t::primary(ui, "Import from CurseForge", 40.0, true).clicked() {
                            self.open_cf_import(None);
                        }
                        if t::secondary(ui, "Browse modpacks", true).clicked() {
                            self.view = View::Browse;
                            self.browse.kind = Kind::Modpack;
                            self.browse.searched = false;
                        }
                    });
                    return;
                }

                // Continue playing: most recently played instance.
                let recent = (0..self.instances.len())
                    .max_by_key(|&i| self.instances[i].meta.last_played.unwrap_or(0))
                    .unwrap_or(0);
                ui.add_space(20.0);
                let busy = self.jobs.busy();
                let mut play = None;
                let mut open = None;
                {
                    let inst = &self.instances[recent];
                    let icon = self.icons.get(inst.meta.icon_url.as_deref());
                    t::card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if t::tile(ui, 72.0, &inst.meta.name, icon.as_ref())
                                .interact(egui::Sense::click())
                                .clicked()
                            {
                                open = Some(recent);
                            }
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.add_space(4.0);
                                let caption =
                                    if inst.meta.last_played.is_some() { "CONTINUE PLAYING" } else { "READY TO PLAY" };
                                ui.label(RichText::new(caption).size(11.0).strong().color(t::MUTED));
                                let name = egui::Label::new(RichText::new(&inst.meta.name).size(20.0).strong())
                                    .sense(egui::Sense::click());
                                if ui.add(name).clicked() {
                                    open = Some(recent);
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} · Minecraft {} · {} mods{}",
                                        inst.meta.loader.label(),
                                        inst.meta.minecraft_version,
                                        inst.meta.mods.len(),
                                        played_text(inst.meta.last_played)
                                            .map(|p| format!(" · played {p}"))
                                            .unwrap_or_default()
                                    ))
                                    .color(t::TEXT2),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if t::play_button(ui, 52.0, "Play", !busy).clicked() {
                                    play = Some(recent);
                                }
                            });
                        });
                    });
                }
                ui.add_space(20.0);

                // Grid of instance cards.
                let filter = self.lib_filter.to_lowercase();
                let items: Vec<usize> = (0..self.instances.len())
                    .filter(|&i| filter.is_empty() || self.instances[i].meta.name.to_lowercase().contains(&filter))
                    .collect();
                let gap = 16.0;
                let cols = ((ui.available_width() + gap) / (250.0 + gap)).floor().max(1.0) as usize;
                let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
                for row in items.chunks(cols) {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &i in row {
                            let inst = &self.instances[i];
                            let icon = self.icons.get(inst.meta.icon_url.as_deref());
                            let card = ui.allocate_ui(Vec2::new(w, 150.0), |ui| {
                                t::card(ui, |ui| {
                                    ui.set_width(w - 30.0);
                                    ui.horizontal(|ui| {
                                        t::tile(ui, 48.0, &inst.meta.name, icon.as_ref());
                                        ui.vertical(|ui| {
                                            ui.add(
                                                egui::Label::new(RichText::new(&inst.meta.name).strong()).truncate(),
                                            );
                                            ui.label(
                                                RichText::new(format!("Minecraft {}", inst.meta.minecraft_version))
                                                    .color(t::MUTED)
                                                    .size(13.0),
                                            );
                                        });
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        t::chip(ui, inst.meta.loader.kind.label());
                                        let mods = if inst.meta.mods.is_empty() {
                                            "No mods".to_string()
                                        } else {
                                            format!("{} mods", inst.meta.mods.len())
                                        };
                                        t::chip(ui, mods);
                                        match &inst.meta.origin {
                                            Origin::CurseForgeInstance { .. } | Origin::CurseForgePack { .. } => {
                                                t::badge(ui, "CurseForge", t::CF, t::CF_BG)
                                            }
                                            Origin::ModrinthPack { .. } => t::badge(ui, "Modrinth", t::MR, t::MR_BG),
                                            Origin::Created => {}
                                        }
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        let played = played_text(inst.meta.last_played)
                                            .unwrap_or_else(|| "Not played yet".into());
                                        ui.label(RichText::new(played).color(t::FAINT).size(12.0));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if t::play_button(ui, 32.0, "Play", !busy).clicked() {
                                                play = Some(i);
                                            }
                                        });
                                    });
                                })
                                .response
                            });
                            let r = card
                                .inner
                                .interact(egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r.clicked() && play.is_none() {
                                open = Some(i);
                            }
                        }
                    });
                    ui.add_space(gap);
                }
                if let Some(i) = play {
                    self.play(&ctx, i);
                } else if let Some(i) = open {
                    self.open_instance(i);
                }
            });
        });
    }

    fn ui_instance(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(idx) = self.selected.filter(|&i| i < self.instances.len()) else {
            self.view = View::Library;
            return;
        };
        self.maybe_fetch_metadata(&ctx, idx);
        let inst = self.instances[idx].clone();
        let busy = self.jobs.busy();
        let updates: Vec<Update> =
            self.updates.as_ref().filter(|(d, _)| *d == inst.dir).map(|(_, u)| u.clone()).unwrap_or_default();

        let mut play = false;
        let mut menu_action: Option<&str> = None;
        egui::Frame::new().fill(t::HEADER).inner_margin(Margin { left: 32, right: 32, top: 18, bottom: 0 }).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
                let back = egui::Label::new(RichText::new("‹  Library").color(t::MUTED).size(13.0))
                    .sense(egui::Sense::click());
                if ui.add(back).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.view = View::Library;
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let icon = self.icons.get(inst.meta.icon_url.as_deref());
                    t::tile(ui, 88.0, &inst.meta.name, icon.as_ref());
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(10.0);
                        ui.label(RichText::new(&inst.meta.name).size(26.0).strong());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            t::chip(ui, format!("Minecraft {}", inst.meta.minecraft_version));
                            t::chip(ui, inst.meta.loader.label());
                            match &inst.meta.origin {
                                Origin::CurseForgePack { version, .. } => t::badge(
                                    ui,
                                    format!(
                                        "CurseForge pack{}",
                                        version.as_ref().map(|v| format!(" {v}")).unwrap_or_default()
                                    ),
                                    t::CF,
                                    t::CF_BG,
                                ),
                                Origin::CurseForgeInstance { .. } => t::badge(ui, "From CurseForge", t::CF, t::CF_BG),
                                Origin::ModrinthPack { .. } => t::badge(ui, "Modrinth pack", t::MR, t::MR_BG),
                                Origin::Created => {}
                            }
                            if let Some(m) = inst.meta.memory_mb {
                                t::chip(ui, format!("{:.0} GB RAM", m as f32 / 1024.0));
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if t::play_button(ui, 56.0, "Play", !busy).clicked() {
                            play = true;
                        }
                        ui.add_space(4.0);
                        let more = t::square_button(ui, Glyph::Dots, "More actions");
                        egui::Popup::menu(&more).show(|ui| {
                            ui.set_min_width(220.0);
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
                                .button(RichText::new("Remove from library").color(t::ERR))
                                .on_hover_text("Files on disk are not deleted.");
                            if remove.clicked() {
                                menu_action = Some("forget");
                            }
                        });
                        if t::square_button(ui, Glyph::Folder, "Open folder").clicked() {
                            let _ = open::that(&inst.dir);
                        }
                    });
                });
                ui.add_space(16.0);
                let mods_label = format!("Mods  {}", inst.meta.mods.len());
                t::tabs(ui, &mut self.inst_tab, &[(InstTab::Mods, mods_label), (InstTab::Settings, "Settings".into())]);
                ui.add_space(12.0);
            },
        );
        let y = ui.min_rect().bottom();
        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t::BORDER));

        if play {
            self.play(&ctx, idx);
        }
        match menu_action {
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

        egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 0 }).show(ui, |ui| {
            self.ui_notices(ui);
        });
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

    fn ui_mods(&mut self, ui: &mut egui::Ui, idx: usize, inst: &Instance, updates: &[Update], busy: bool) {
        let ctx = ui.ctx().clone();
        let disabled = inst.meta.mods.iter().filter(|m| !m.enabled).count();
        let unknown = inst.meta.mods.iter().filter(|m| m.source == ModSource::Local).count();
        egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 14, bottom: 10 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.mod_filter)
                        .hint_text(format!("Search {} mods", inst.meta.mods.len()))
                        .desired_width(240.0)
                        .margin(Margin::symmetric(10, 8)),
                );
                let mut opts = vec![(ModFilter::All, "All".to_string())];
                if !updates.is_empty() {
                    opts.push((ModFilter::Updates, format!("Updates {}", updates.len())));
                }
                if disabled > 0 {
                    opts.push((ModFilter::Disabled, format!("Disabled {disabled}")));
                }
                if unknown > 0 {
                    opts.push((ModFilter::Unknown, format!("Unknown {unknown}")));
                }
                let refs: Vec<(ModFilter, &str)> = opts.iter().map(|(f, s)| (*f, s.as_str())).collect();
                t::segmented(ui, &mut self.mod_view, &refs);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if t::primary(ui, "+ Add mods", 36.0, true).clicked() {
                        self.view = View::Browse;
                        self.browse.kind = Kind::Mod;
                        self.browse.match_instance = true;
                        self.browse.searched = false;
                    }
                    if !updates.is_empty() {
                        let label = format!("Update all ({})", updates.len());
                        if t::tinted(ui, &label, t::WARN, t::WARN_BG, !busy).clicked() {
                            let mut i2 = inst.clone();
                            let ups = updates.to_vec();
                            self.updates = None;
                            self.jobs.spawn(&ctx, "Updating mods…", move |r| {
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
                                    format!(
                                        "Updated {} of {} mod(s). Problems: {}",
                                        ups.len() - errs.len(),
                                        ups.len(),
                                        errs.join("; ")
                                    )
                                };
                                Outcome::Instance { inst: i2, report: Default::default(), note: Some(note) }
                            });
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
        let row_h = 60.0;
        egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 16 }).show(ui, |ui| {
            if inst.meta.mods.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No mods yet").size(18.0).strong());
                    ui.label(RichText::new("Use Add mods to search Modrinth and CurseForge.").color(t::MUTED));
                });
                return;
            }
            egui::Frame::new().stroke(Stroke::new(1.0, t::LINE)).corner_radius(CornerRadius::same(14)).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                    ui,
                    row_h,
                    rows.len(),
                    |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for &i in &rows[range] {
                            let m = &inst.meta.mods[i];
                            let icon = self.icons.get(m.icon_url.as_deref());
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), egui::Sense::hover());
                            ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, t::LINE));
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rect.shrink2(Vec2::new(16.0, 10.0)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            let ui = &mut child;
                            // Right side first so long names truncate before it.
                            let mut on = m.enabled;
                            let right = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if t::toggle(ui, &mut on).changed() {
                                    toggle = Some((m.file_name.clone(), on));
                                }
                                ui.add_space(10.0);
                                let (src, color) = match m.source {
                                    ModSource::CurseForge { .. } => ("CurseForge", t::CF),
                                    ModSource::Modrinth { .. } => ("Modrinth", t::MR),
                                    ModSource::Local => ("Local file", t::MUTED),
                                };
                                ui.add_sized(
                                    [90.0, 20.0],
                                    egui::Label::new(RichText::new(src).color(color).size(12.0)),
                                );
                                if let Some(u) = updates.iter().find(|u| u.file_name == m.file_name) {
                                    t::badge(ui, format!("Update to {}", u.new_label), t::WARN, t::WARN_BG);
                                }
                                ui.add_space(12.0);
                                // Left side fills what's left.
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    if !m.enabled {
                                        ui.set_opacity(0.45);
                                    }
                                    t::tile(ui, 40.0, m.title(), icon.as_ref());
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.add(egui::Label::new(RichText::new(m.title()).strong()).truncate());
                                        ui.add(
                                            egui::Label::new(RichText::new(&m.file_name).color(t::MUTED).size(12.5))
                                                .truncate(),
                                        );
                                    });
                                });
                            });
                            let _ = right;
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
    }

    fn ui_instance_settings(&mut self, ui: &mut egui::Ui, idx: usize) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin::symmetric(32, 20)).show(ui, |ui| {
                ui.set_max_width(640.0);
                let inst = &mut self.instances[idx];
                let mut changed = false;
                t::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Name").strong());
                    changed |= ui
                        .add(egui::TextEdit::singleline(&mut inst.meta.name).desired_width(f32::INFINITY))
                        .lost_focus();
                    ui.add_space(10.0);
                    ui.label(RichText::new("Memory").strong());
                    let mut custom = inst.meta.memory_mb.is_some();
                    if ui.checkbox(&mut custom, "Use a custom amount for this instance").changed() {
                        inst.meta.memory_mb = custom.then_some(4096);
                        changed = true;
                    }
                    if let Some(mb) = &mut inst.meta.memory_mb {
                        let r = ui.add(egui::Slider::new(mb, 1024..=32768).step_by(512.0).suffix(" MB"));
                        changed |= r.drag_stopped() || r.lost_focus();
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("Extra Java arguments").strong());
                    let mut args = inst.meta.java_args.clone().unwrap_or_default();
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut args)
                            .hint_text("e.g. -XX:+UseG1GC")
                            .desired_width(f32::INFINITY),
                    );
                    if r.changed() {
                        inst.meta.java_args = (!args.trim().is_empty()).then_some(args);
                    }
                    changed |= r.lost_focus();
                    ui.add_space(10.0);
                    ui.label(RichText::new("Folder").strong());
                    ui.label(RichText::new(inst.dir.display().to_string()).color(t::MUTED).monospace());
                });
                if changed {
                    let _ = inst.save();
                }
            });
        });
    }

    fn ui_browse(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut search = false;
        egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 18, bottom: 14 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Browse").size(22.0).strong());
                ui.add_space(8.0);
                if t::segmented(ui, &mut self.browse.kind, &[(Kind::Mod, "Mods"), (Kind::Modpack, "Modpacks")]) {
                    search = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.browse.kind == Kind::Mod && !self.instances.is_empty() {
                        let label = |i: &Instance| {
                            format!("{} ({} {})", i.meta.name, i.meta.loader.kind.label(), i.meta.minecraft_version)
                        };
                        let current = self.selected_instance().map(label).unwrap_or_default();
                        let mut pick = None;
                        egui::ComboBox::from_id_salt("target").selected_text(current).width(280.0).show_ui(ui, |ui| {
                            for (i, inst) in self.instances.iter().enumerate() {
                                if ui.selectable_label(self.selected == Some(i), label(inst)).clicked() {
                                    pick = Some(i);
                                }
                            }
                        });
                        if let Some(i) = pick {
                            self.selected = Some(i);
                            search = true;
                        }
                        ui.label(RichText::new("Installing into").color(t::MUTED));
                    }
                });
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 330.0;
                let hint = if self.browse.kind == Kind::Mod {
                    "Search mods on Modrinth and CurseForge"
                } else {
                    "Search modpacks on Modrinth and CurseForge"
                };
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.browse.text)
                        .hint_text(hint)
                        .desired_width(w.max(200.0))
                        .font(egui::FontId::proportional(15.0))
                        .margin(Margin::symmetric(14, 12)),
                );
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    search = true;
                }
                let src_toggle = |ui: &mut egui::Ui, on: bool, label: &str, fg: Color32, bg: Color32| {
                    let text = RichText::new(label).color(if on { fg } else { t::MUTED });
                    let b = egui::Button::new(text)
                        .fill(if on { bg } else { Color32::TRANSPARENT })
                        .stroke(Stroke::new(1.0, if on { bg } else { t::BORDER }))
                        .min_size(Vec2::new(0.0, 42.0));
                    ui.add(b).clicked()
                };
                if src_toggle(ui, self.browse.modrinth, "Modrinth", t::MR, t::MR_BG) {
                    self.browse.modrinth = !self.browse.modrinth;
                    search = true;
                }
                if src_toggle(ui, self.browse.curseforge, "CurseForge", t::CF, t::CF_BG) {
                    self.browse.curseforge = !self.browse.curseforge;
                    search = true;
                }
                if ui.add(egui::Button::new("Search").min_size(Vec2::new(0.0, 42.0))).clicked() {
                    search = true;
                }
            });
            if self.browse.kind == Kind::Mod && self.selected_instance().is_some() {
                ui.add_space(4.0);
                let r = ui.checkbox(
                    &mut self.browse.match_instance,
                    RichText::new("Only show mods that work with this instance").color(t::MUTED),
                );
                if r.changed() {
                    search = true;
                }
            }
        });
        let y = ui.min_rect().bottom();
        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t::BORDER));
        if search || !self.browse.searched {
            self.run_search(&ctx, false);
        }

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
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 24 }).show(ui, |ui| {
                self.ui_notices(ui);
                ui.add_space(14.0);
                if self.browse.hits.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(if busy { "Searching…" } else { "No results" }).color(t::MUTED));
                    });
                }
                let gap = 12.0;
                let cols = if ui.available_width() > 900.0 { 2 } else { 1 };
                let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
                for (r, row) in self.browse.hits.chunks(cols).enumerate() {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (c, h) in row.iter().enumerate() {
                            let icon = self.icons.get(h.icon_url.as_deref());
                            ui.allocate_ui(Vec2::new(w, 90.0), |ui| {
                                t::card(ui, |ui| {
                                    ui.set_width(w - 30.0);
                                    ui.horizontal(|ui| {
                                        t::tile(ui, 56.0, &h.title, icon.as_ref());
                                        ui.add_space(4.0);
                                        let text_w = (ui.available_width() - 150.0).max(80.0);
                                        ui.vertical(|ui| {
                                            ui.set_width(text_w);
                                            ui.spacing_mut().item_spacing.y = 3.0;
                                            ui.horizontal(|ui| {
                                                let (fg, bg) = if h.source == Source::Modrinth {
                                                    (t::MR, t::MR_BG)
                                                } else {
                                                    (t::CF, t::CF_BG)
                                                };
                                                ui.add(egui::Label::new(RichText::new(&h.title).strong()).truncate());
                                                t::badge(ui, h.source.label(), fg, bg);
                                            });
                                            ui.add(
                                                egui::Label::new(RichText::new(&h.summary).color(t::TEXT2).size(13.0))
                                                    .truncate(),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "by {} · {} downloads",
                                                    h.author,
                                                    t::human(h.downloads)
                                                ))
                                                .color(t::FAINT)
                                                .size(12.0),
                                            );
                                        });
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let have = !is_pack && installed.contains(&h.id);
                                            if have {
                                                ui.add_enabled(false, egui::Button::new("Installed"));
                                            } else if t::primary(
                                                ui,
                                                if is_pack { "Install pack" } else { "Install" },
                                                34.0,
                                                !busy,
                                            )
                                            .clicked()
                                            {
                                                install = Some(r * cols + c);
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(RichText::new("Page").color(t::MUTED))
                                                        .frame(false),
                                                )
                                                .clicked()
                                            {
                                                let _ = open::that(&h.page_url);
                                            }
                                        });
                                    });
                                });
                            });
                        }
                    });
                    ui.add_space(gap);
                }
                if (self.browse.hits.len() as u64) < self.browse.total && !busy && !self.browse.hits.is_empty() {
                    ui.vertical_centered(|ui| {
                        if t::secondary(ui, "Load more", true).clicked() {
                            self.browse.page += 1;
                            self.run_search(&ctx, true);
                        }
                    });
                }
            });
        });
        if let Some(i) = install {
            let hit = self.browse.hits[i].clone();
            self.install_hit(&ctx, hit);
        }
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        Self::header(ui, |ui| {
            ui.label(RichText::new("Settings").size(22.0).strong());
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin::symmetric(32, 12)).show(ui, |ui| {
                ui.set_max_width(720.0);
                self.ui_notices(ui);
                ui.add_space(8.0);

                section(ui, "Microsoft account", "Needed to play. Your sign-in stays on this PC.", |ui| {
                    match self.accounts.active().map(|a| (a.name.clone(), a.uuid.clone())) {
                        Some((name, uuid)) => {
                            ui.horizontal(|ui| {
                                t::tile(ui, 36.0, &name, None);
                                ui.label(RichText::new(&name).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if t::secondary(ui, "Sign out", true).clicked() {
                                        self.accounts.remove(&uuid);
                                        let _ = self.accounts.save();
                                    }
                                });
                            });
                        }
                        None => {
                            ui.label(RichText::new("Not signed in.").color(t::MUTED));
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("Azure app id").color(t::TEXT2));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_client_id)
                                .desired_width(340.0)
                                .margin(Margin::symmetric(10, 8)),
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
                        egui::Frame::new()
                            .fill(t::ACCENT_BG)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.label("In the browser window that opened, enter this code:");
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&dc.user_code).monospace().size(24.0).strong().color(t::ACCENT));
                                    if t::secondary(ui, "Copy", true).clicked() {
                                        ui.ctx().copy_text(dc.user_code.clone());
                                    }
                                });
                                ui.hyperlink(&dc.verification_uri);
                                ui.label(RichText::new("Waiting for you to finish signing in…").color(t::MUTED));
                            });
                    } else if t::primary(ui, "Sign in with Microsoft", 38.0, !self.settings_client_id.trim().is_empty())
                        .clicked()
                    {
                        let client_id = self.settings_client_id.trim().to_string();
                        self.library.msa_client_id = Some(client_id.clone());
                        self.save_library();
                        self.jobs.spawn_quiet(&ctx, move |r| {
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

                section(
                    ui,
                    "CurseForge",
                    "An API key lets UniLoader search and download from CurseForge. Modrinth needs nothing.",
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.settings_key)
                                    .password(true)
                                    .hint_text("API key")
                                    .desired_width(340.0)
                                    .margin(Margin::symmetric(10, 8)),
                            );
                            if t::secondary(ui, "Save", true).clicked() {
                                let k = self.settings_key.trim().to_string();
                                self.library.curseforge_api_key = (!k.is_empty()).then_some(k);
                                self.save_library();
                                self.info("CurseForge key saved.");
                            }
                        });
                        if ui.link("Get a free key at console.curseforge.com").clicked() {
                            let _ = open::that("https://console.curseforge.com/");
                        }
                    },
                );

                section(ui, "Memory", "Default for instances that don't set their own.", |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut self.settings_memory, 1024..=32768).step_by(512.0).suffix(" MB"));
                        if t::secondary(ui, "Save", true).clicked() {
                            self.library.default_memory_mb = Some(self.settings_memory);
                            self.save_library();
                        }
                    });
                });

                section(ui, "Storage", "Where new instances and shared game files go.", |ui| {
                    for (label, dir) in
                        [("Instances", self.instances_root.clone()), ("Game files and Java", paths::game_root_dir())]
                    {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).color(t::TEXT2));
                            ui.label(RichText::new(dir.display().to_string()).monospace().color(t::MUTED));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if t::secondary(ui, "Open", true).clicked() {
                                    let _ = std::fs::create_dir_all(&dir);
                                    let _ = open::that(&dir);
                                }
                            });
                        });
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("UniLoader {} · no ads, no accounts, no tracking.", env!("CARGO_PKG_VERSION")))
                        .color(t::FAINT),
                );
            });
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
                ui.label(RichText::new("Name").color(t::TEXT2));
                ui.add(
                    egui::TextEdit::singleline(&mut ni.name)
                        .hint_text("My instance")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 8)),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Minecraft version").color(t::TEXT2));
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
                ui.label(RichText::new("Mod loader").color(t::TEXT2));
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
                    ui.label(RichText::new("Loader version").color(t::TEXT2));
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
                    .color(t::TEXT2),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let text = if imp.root.as_os_str().is_empty() {
                        "No Instances folder found".into()
                    } else {
                        imp.root.display().to_string()
                    };
                    ui.label(RichText::new(text).monospace().color(t::MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if t::secondary(ui, "Choose folder…", true).clicked() {
                            choose = true;
                        }
                    });
                });
                ui.add_space(6.0);
                egui::Frame::new()
                    .stroke(Stroke::new(1.0, t::LINE))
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
                                    .color(t::MUTED),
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
        ui.label(RichText::new(title).size(16.0).strong());
        ui.label(RichText::new(subtitle).color(t::MUTED));
        ui.add_space(8.0);
        add(ui);
    });
    ui.add_space(12.0);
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
            "instance" => View::Instance,
            "browse" => View::Browse,
            "settings" => View::Settings,
            _ => View::Library,
        };
        if view == "instance" {
            self.selected = Some(0);
            self.metadata_fetched.extend(self.instances.iter().map(|i| i.dir.clone()));
        }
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

        egui::Panel::left("rail")
            .exact_size(72.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(t::RAIL).stroke(Stroke::new(1.0, t::LINE)))
            .show(ui, |ui| self.ui_rail(ui));
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(egui::Frame::new().fill(t::RAIL).inner_margin(Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| match &self.jobs.status {
                    Some(s) => {
                        ui.spinner();
                        ui.label(RichText::new(s).size(12.5).color(t::TEXT2));
                    }
                    None if self.running_games > 0 => {
                        let text = format!("Minecraft running ({})", self.running_games);
                        ui.label(RichText::new(text).size(12.5).color(t::ACCENT));
                    }
                    None => {
                        let who = self
                            .accounts
                            .active()
                            .map(|a| format!("Signed in as {}", a.name))
                            .unwrap_or_else(|| "Not signed in".into());
                        ui.label(RichText::new(who).size(12.5).color(t::FAINT));
                    }
                });
            });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(t::BG)).show(ui, |ui| match self.view {
            View::Library => self.ui_library(ui),
            View::Instance => self.ui_instance(ui),
            View::Browse => self.ui_browse(ui),
            View::Settings => self.ui_settings(ui),
        });
        self.ui_cf_import(&ctx);
        self.ui_new_instance(&ctx);
    }
}
