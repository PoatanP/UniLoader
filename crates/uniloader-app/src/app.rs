use std::path::PathBuf;

use eframe::egui::{self, Color32, RichText};
use uniloader_core::catalog::{self, Hit, Kind, Query, Source, Update};
use uniloader_core::curseforge::{instance_import, manifest};
use uniloader_core::instance::{Instance, Library, ModSource, Origin};
use uniloader_core::launch::auth::{self, Accounts, DeviceCode};
use uniloader_core::launch::{self as launcher, version::GameRoot};
use uniloader_core::{modrinth, paths};

use crate::jobs::{Jobs, Outcome};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Instance,
    Browse,
    Settings,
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

pub struct App {
    library: Library,
    instances: Vec<Instance>,
    selected: Option<usize>,
    tab: Tab,
    browse: Browse,
    jobs: Jobs,
    notices: Vec<Notice>,
    updates: Option<(PathBuf, Vec<Update>)>,
    mod_filter: String,
    cf_import: Option<CfImport>,
    settings_key: String,
    settings_client_id: String,
    settings_memory: u32,
    instances_root: PathBuf,
    accounts: Accounts,
    device_code: Option<DeviceCode>,
    running_games: usize,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style(&cc.egui_ctx);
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
            tab: Tab::Instance,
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
            notices,
            updates: None,
            mod_filter: String::new(),
            cf_import: None,
            settings_key,
            settings_client_id,
            settings_memory,
            instances_root: paths::default_instances_dir(),
            accounts: Accounts::load(),
            device_code: None,
            running_games: 0,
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

    fn play(&mut self, ctx: &egui::Context, inst: Instance) {
        let Some(client_id) = self.library.msa_client_id.clone().filter(|c| !c.trim().is_empty()) else {
            self.error("Set up Microsoft sign-in in Settings before playing.");
            self.tab = Tab::Settings;
            return;
        };
        let Some(acc) = self.accounts.active().cloned() else {
            self.error("Sign in with your Microsoft account in Settings before playing.");
            self.tab = Tab::Settings;
            return;
        };
        let memory = self.library.default_memory_mb.unwrap_or(4096);
        self.jobs.spawn(ctx, &format!("Preparing {}…", inst.meta.name), move |r| {
            let acc = match auth::refresh_if_needed(&client_id, &acc) {
                Ok(a) => a,
                Err(e) => return Outcome::Error(e.to_string()),
            };
            // Save refreshed tokens.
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
            game_version: inst.map(|i| i.meta.minecraft_version.clone()),
            loader: inst
                .map(|i| i.meta.loader.kind)
                .filter(|k| *k != uniloader_core::loader::LoaderKind::Vanilla && self.browse.kind == Kind::Mod),
            page: self.browse.page,
            page_size: 20,
            curseforge: self.browse.curseforge,
            modrinth: self.browse.modrinth,
        };
        self.browse.results_kind = self.browse.kind;
        let key = self.cf_key();
        self.jobs.spawn(ctx, "Searching…", move |_| Outcome::Search {
            result: catalog::search(&q, key.as_deref()),
            append,
        });
    }

    fn install_hit(&mut self, ctx: &egui::Context, hit: Hit) {
        let key = self.cf_key();
        match self.browse.results_kind == Kind::Modpack {
            true => {
                let root = self.instances_root.clone();
                self.jobs.spawn(ctx, &format!("Installing {}…", hit.title), move |r| match catalog::install_modpack(
                    &hit,
                    &root,
                    key.as_deref(),
                    |s| r.progress(s),
                ) {
                    Ok((inst, report)) => {
                        Outcome::Instance { note: Some(format!("Installed modpack {}.", inst.meta.name)), inst, report }
                    }
                    Err(e) => Outcome::Error(format!("Couldn't install {}: {e}", hit.title)),
                });
            }
            false => {
                let Some(mut inst) = self.selected_instance().cloned() else {
                    self.error("Pick an instance on the left first.");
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
        }
    }

    fn open_cf_import(&mut self, root: Option<PathBuf>) {
        let root = root.or_else(|| paths::find_curseforge_instance_dirs().into_iter().next());
        let Some(root) = root else {
            if !self.instances.is_empty() || !self.library.instance_dirs.is_empty() {
                self.info("Couldn't find the CurseForge Instances folder automatically. Use \"Choose folder…\" to point at it.");
            }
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
        let Some(file) =
            rfd::FileDialog::new().set_title("Import a modpack").add_filter("Modpack", &["zip", "mrpack"]).pick_file()
        else {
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
                Ok((inst, report)) => {
                    Outcome::Instance { note: Some(format!("Imported {}.", inst.meta.name)), inst, report }
                }
                Err(e) => Outcome::Error(format!("Couldn't import {}: {e}", file.display())),
            }
        });
    }

    // ------------------------------------------------------------------ ui

    fn ui_notices(&mut self, ui: &mut egui::Ui) {
        let mut close = None;
        for (i, n) in self.notices.iter().enumerate() {
            let fill = if n.error { Color32::from_rgb(70, 30, 30) } else { Color32::from_rgb(30, 50, 45) };
            egui::Frame::new().fill(fill).inner_margin(8.0).corner_radius(6.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(&n.text);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            close = Some(i);
                        }
                    });
                });
                for (name, url) in &n.links {
                    ui.hyperlink_to(name, url);
                }
            });
            ui.add_space(4.0);
        }
        if let Some(i) = close {
            self.notices.remove(i);
        }
    }

    fn ui_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.heading(RichText::new("UniLoader").strong());
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Import from CurseForge").clicked() {
                self.open_cf_import(None);
            }
            if ui.button("Import pack file…").clicked() {
                self.import_pack_file(ui.ctx());
            }
        });
        ui.separator();
        let mut clicked = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.instances.is_empty() {
                ui.weak("No instances yet. Import your CurseForge instances or install a modpack from Browse.");
            }
            for (i, inst) in self.instances.iter().enumerate() {
                let sel = self.selected == Some(i);
                let text =
                    format!("{}\n{} · {}", inst.meta.name, inst.meta.minecraft_version, inst.meta.loader.label());
                if ui.add_sized([ui.available_width(), 38.0], egui::Button::selectable(sel, text)).clicked() {
                    clicked = Some(i);
                }
            }
        });
        if let Some(i) = clicked {
            self.selected = Some(i);
            self.tab = Tab::Instance;
            self.updates = None;
        }
    }

    fn ui_instance(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(idx) = self.selected else {
            ui.weak("Select an instance on the left.");
            return;
        };
        let inst = self.instances[idx].clone();
        ui.horizontal(|ui| {
            ui.heading(&inst.meta.name);
            ui.weak(format!("Minecraft {} · {}", inst.meta.minecraft_version, inst.meta.loader.label()));
        });
        ui.weak(inst.dir.display().to_string());
        ui.add_space(4.0);
        let busy = self.jobs.busy();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!busy, egui::Button::new(RichText::new("▶ Play").strong())).clicked() {
                self.play(&ctx, inst.clone());
            }
            if ui.button("Open folder").clicked() {
                let _ = open::that(&inst.dir);
            }
            if ui.add_enabled(!busy, egui::Button::new("Check for updates")).clicked() {
                let key = self.cf_key();
                let i2 = inst.clone();
                self.jobs.spawn(&ctx, "Checking for updates…", move |_| {
                    match catalog::check_updates(&i2, key.as_deref()) {
                        Ok(updates) => Outcome::Updates { dir: i2.dir.clone(), updates },
                        Err(e) => Outcome::Error(format!("Update check failed: {e}")),
                    }
                });
            }
            let locals = inst.meta.mods.iter().filter(|m| m.source == ModSource::Local).count();
            if locals > 0
                && ui
                    .add_enabled(!busy, egui::Button::new(format!("Identify {locals} unknown mod(s)")))
                    .on_hover_text("Look these jars up on Modrinth and CurseForge so they can be updated")
                    .clicked()
            {
                let key = self.cf_key();
                let mut i2 = inst.clone();
                self.jobs.spawn(&ctx, "Identifying mods…", move |_| {
                    match catalog::identify_local_mods(&mut i2, key.as_deref()) {
                        Ok(n) => Outcome::Instance {
                            note: Some(format!("Identified {n} of {locals} mod(s).")),
                            inst: i2,
                            report: Default::default(),
                        },
                        Err(e) => Outcome::Error(format!("Couldn't identify mods: {e}")),
                    }
                });
            }
            if ui.button("Export CurseForge zip…").clicked() {
                if let Some(out) = rfd::FileDialog::new()
                    .set_file_name(format!("{}.zip", inst.meta.name))
                    .add_filter("CurseForge modpack", &["zip"])
                    .save_file()
                {
                    let i2 = inst.clone();
                    self.jobs.spawn(&ctx, "Exporting…", move |_| {
                        match manifest::export_pack(&i2, &out, &manifest::ExportOptions::default()) {
                            Ok(m) => Outcome::Info(format!(
                                "Exported {} ({} CurseForge mods referenced, other mods bundled) to {}.",
                                i2.meta.name,
                                m.files.len(),
                                out.display()
                            )),
                            Err(e) => Outcome::Error(format!("Export failed: {e}")),
                        }
                    });
                }
            }
            if ui
                .button("Remove from list")
                .on_hover_text("Forgets this instance. Files on disk are not deleted.")
                .clicked()
            {
                self.library.forget(&inst.dir);
                self.save_library();
                self.reload();
            }
        });

        // Updates panel
        if let Some((dir, updates)) = self.updates.clone() {
            if dir == inst.dir && !updates.is_empty() {
                ui.add_space(6.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("{} update(s) available", updates.len()));
                        if ui.add_enabled(!busy, egui::Button::new("Update all")).clicked() {
                            let mut i2 = inst.clone();
                            let ups = updates.clone();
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
                    });
                    for u in &updates {
                        ui.label(format!("{}  →  {}", u.title, u.new_label));
                    }
                });
            }
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.strong(format!("Mods ({})", inst.meta.mods.len()));
            ui.add(egui::TextEdit::singleline(&mut self.mod_filter).hint_text("Filter").desired_width(180.0));
            if ui.button("Add mods").clicked() {
                self.tab = Tab::Browse;
                self.browse.kind = Kind::Mod;
            }
        });
        ui.separator();
        let filter = self.mod_filter.to_lowercase();
        let mut toggle: Option<(String, bool)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("mods").striped(true).num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                for m in &inst.meta.mods {
                    if !filter.is_empty()
                        && !m.title().to_lowercase().contains(&filter)
                        && !m.file_name.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    let mut on = m.enabled;
                    if ui.checkbox(&mut on, "").on_hover_text("Enabled").changed() {
                        toggle = Some((m.file_name.clone(), on));
                    }
                    ui.vertical(|ui| {
                        ui.label(m.title());
                        if m.display_name.is_some() {
                            ui.weak(&m.file_name);
                        }
                    });
                    ui.weak(match m.source {
                        ModSource::CurseForge { .. } => "CurseForge",
                        ModSource::Modrinth { .. } => "Modrinth",
                        ModSource::Local => "Local file",
                    });
                    ui.end_row();
                }
            });
        });
        if let Some((name, on)) = toggle {
            if let Err(e) = self.instances[idx].set_mod_enabled(&name, on) {
                self.error(format!("Couldn't change {name}: {e}"));
            }
        }
        if let Origin::CurseForgePack { version: Some(v), .. } = &inst.meta.origin {
            ui.weak(format!("From CurseForge modpack, version {v}"));
        }
    }

    fn ui_browse(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut search = false;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.browse.kind, Kind::Mod, "Mods");
            ui.selectable_value(&mut self.browse.kind, Kind::Modpack, "Modpacks");
            ui.separator();
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.browse.text)
                    .hint_text("Search CurseForge and Modrinth")
                    .desired_width(280.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                search = true;
            }
            if ui.button("Search").clicked() {
                search = true;
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.browse.modrinth, "Modrinth");
            ui.checkbox(&mut self.browse.curseforge, "CurseForge");
            if let Some(inst) = self.selected_instance() {
                let label = format!(
                    "Only show what works with {} ({} {})",
                    inst.meta.name,
                    inst.meta.minecraft_version,
                    inst.meta.loader.kind.label()
                );
                ui.checkbox(&mut self.browse.match_instance, label);
            }
        });
        if search {
            self.run_search(&ctx, false);
        }
        ui.separator();
        let busy = self.jobs.busy();
        let mut install = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if self.browse.hits.is_empty() {
                ui.weak(if self.browse.searched {
                    "No results."
                } else {
                    "Search for a mod or modpack. Press Enter with an empty box to see popular ones."
                });
            }
            for (i, h) in self.browse.hits.iter().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&h.title);
                                ui.weak(format!("by {} · {} downloads", h.author, human(h.downloads)));
                                let c = match h.source {
                                    Source::Modrinth => Color32::from_rgb(40, 180, 110),
                                    Source::CurseForge => Color32::from_rgb(230, 120, 50),
                                };
                                ui.label(RichText::new(h.source.label()).color(c).small());
                            });
                            ui.label(&h.summary);
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label =
                                if self.browse.results_kind == Kind::Modpack { "Install pack" } else { "Install" };
                            if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                                install = Some(i);
                            }
                            if ui.button("Page").clicked() {
                                let _ = open::that(&h.page_url);
                            }
                        });
                    });
                });
            }
            if self.browse.searched
                && (self.browse.hits.len() as u64) < self.browse.total
                && !busy
                && ui.button("Load more").clicked()
            {
                self.browse.page += 1;
                self.run_search(&ctx, true);
            }
        });
        if let Some(i) = install {
            let hit = self.browse.hits[i].clone();
            self.install_hit(&ctx, hit);
        }
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.add_space(8.0);
        ui.strong("CurseForge API key");
        ui.label("Needed to search and download from CurseForge. Modrinth works without one. Get a free key at:");
        ui.hyperlink("https://console.curseforge.com/");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.settings_key).password(true).desired_width(360.0));
            if ui.button("Save").clicked() {
                let k = self.settings_key.trim().to_string();
                self.library.curseforge_api_key = (!k.is_empty()).then_some(k);
                self.save_library();
                self.info("Saved.");
            }
        });
        ui.add_space(12.0);
        ui.strong("Microsoft account");
        let ctx = ui.ctx().clone();
        match self.accounts.active().map(|a| (a.name.clone(), a.uuid.clone())) {
            Some((name, uuid)) => {
                ui.horizontal(|ui| {
                    ui.label(format!("Signed in as {name}"));
                    if ui.button("Sign out").clicked() {
                        self.accounts.remove(&uuid);
                        let _ = self.accounts.save();
                    }
                });
            }
            None => {
                ui.label("Sign in to play. This needs an Azure app id that Mojang has approved for Minecraft (see the README for how to get one).");
            }
        }
        ui.horizontal(|ui| {
            ui.label("Azure app id");
            ui.add(egui::TextEdit::singleline(&mut self.settings_client_id).desired_width(300.0));
            if ui.button("Save").clicked() {
                let c = self.settings_client_id.trim().to_string();
                self.library.msa_client_id = (!c.is_empty()).then_some(c);
                self.save_library();
            }
        });
        if let Some(dc) = &self.device_code {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label("In the browser window that opened, enter this code:");
                ui.horizontal(|ui| {
                    ui.heading(RichText::new(&dc.user_code).monospace().strong());
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(dc.user_code.clone());
                    }
                });
                ui.hyperlink(&dc.verification_uri);
                ui.weak("Waiting for you to finish signing in…");
            });
        } else if ui
            .add_enabled(!self.settings_client_id.trim().is_empty(), egui::Button::new("Sign in with Microsoft"))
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

        ui.add_space(12.0);
        ui.strong("Memory");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.settings_memory, 1024..=32768).step_by(512.0).suffix(" MB"));
            if ui.button("Save").clicked() {
                self.library.default_memory_mb = Some(self.settings_memory);
                self.save_library();
            }
        });
        ui.weak("Used for instances that don't set their own. Imported CurseForge instances keep their setting.");

        ui.add_space(12.0);
        ui.strong("New instances and modpacks go to");
        ui.horizontal(|ui| {
            ui.monospace(self.instances_root.display().to_string());
            if ui.button("Open").clicked() {
                let _ = std::fs::create_dir_all(&self.instances_root);
                let _ = open::that(&self.instances_root);
            }
        });
        ui.add_space(12.0);
        ui.weak(format!("UniLoader {} · no ads, no accounts, no tracking.", env!("CARGO_PKG_VERSION")));
    }

    fn ui_cf_import(&mut self, ctx: &egui::Context) {
        let Some(imp) = &mut self.cf_import else {
            return;
        };
        let mut open = true;
        let mut start = None;
        let mut choose = false;
        egui::Window::new("Import from CurseForge").open(&mut open).collapsible(false).default_width(520.0).show(ctx, |ui| {
            ui.label("UniLoader uses your CurseForge instances where they are. It only adds a small uniloader.json file to each one, and CurseForge keeps working with them.");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.monospace(if imp.root.as_os_str().is_empty() { "No Instances folder found".into() } else { imp.root.display().to_string() });
                if ui.button("Choose folder…").clicked() {
                    choose = true;
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                if imp.found.is_empty() {
                    ui.weak("No CurseForge instances in this folder. Pick the folder that contains your instance folders (each has a minecraftinstance.json).");
                }
                for (_, name, on) in &mut imp.found {
                    ui.checkbox(on, name.as_str());
                }
            });
            ui.separator();
            let n = imp.found.iter().filter(|f| f.2).count();
            if ui.add_enabled(n > 0, egui::Button::new(format!("Import {n} instance(s)"))).clicked() {
                start = Some(imp.found.iter().filter(|f| f.2).map(|f| f.0.clone()).collect::<Vec<_>>());
            }
        });
        if choose {
            if let Some(dir) = rfd::FileDialog::new().set_title("CurseForge Instances folder").pick_folder() {
                // Accept either the Instances folder or a single instance folder.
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
            self.jobs.spawn(ctx, "Importing CurseForge instances…", move |r| {
                let mut ok = Vec::new();
                let mut errors = Vec::new();
                for (i, d) in dirs.iter().enumerate() {
                    r.progress(format!("Importing {}/{}", i + 1, dirs.len()));
                    match instance_import::adopt(d) {
                        Ok(_) => ok.push(d.clone()),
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        for o in self.jobs.poll() {
            self.handle(o);
        }

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| match &self.jobs.status {
                Some(s) => {
                    ui.spinner();
                    ui.label(s);
                }
                None if self.running_games > 0 => {
                    ui.label(format!("Minecraft running ({})", self.running_games));
                }
                None => {
                    ui.weak("Ready");
                }
            });
        });
        egui::Panel::left("instances").resizable(true).default_size(250.0).show(ui, |ui| self.ui_sidebar(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Instance, "Instance");
                ui.selectable_value(&mut self.tab, Tab::Browse, "Browse");
                ui.selectable_value(&mut self.tab, Tab::Settings, "Settings");
            });
            ui.separator();
            self.ui_notices(ui);
            match self.tab {
                Tab::Instance => self.ui_instance(ui),
                Tab::Browse => self.ui_browse(ui),
                Tab::Settings => self.ui_settings(ui),
            }
        });
        self.ui_cf_import(&ctx);
    }
}

fn human(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

fn style(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::dark());
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
    });
}
