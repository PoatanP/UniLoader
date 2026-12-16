//! One catalogue over CurseForge and Modrinth: search both, install from
//! either, and check installed mods for updates.

use std::collections::{HashMap, HashSet};

use crate::curseforge::api::{self as cf, CurseForge};
use crate::error::{Error, Result};
use crate::instance::{Instance, ModEntry, ModSource};
use crate::loader::LoaderKind;
use crate::modrinth::api::{self as mr, Modrinth};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    CurseForge,
    Modrinth,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::CurseForge => "CurseForge",
            Self::Modrinth => "Modrinth",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Mod,
    Modpack,
    ResourcePack,
    DataPack,
    Shader,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Modpack, Kind::Mod, Kind::ResourcePack, Kind::DataPack, Kind::Shader];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Mod => "Mods",
            Kind::Modpack => "Modpacks",
            Kind::ResourcePack => "Resource Packs",
            Kind::DataPack => "Data Packs",
            Kind::Shader => "Shaders",
        }
    }

    /// Modrinth's project type name (also used for category tags).
    pub fn modrinth_type(self) -> &'static str {
        self.mr().facet()
    }

    fn mr(self) -> mr::ProjectType {
        match self {
            Kind::Mod => mr::ProjectType::Mod,
            Kind::Modpack => mr::ProjectType::Modpack,
            Kind::ResourcePack => mr::ProjectType::ResourcePack,
            Kind::DataPack => mr::ProjectType::DataPack,
            Kind::Shader => mr::ProjectType::Shader,
        }
    }

    fn cf_class(self) -> u32 {
        match self {
            Kind::Mod => cf::CLASS_MODS,
            Kind::Modpack => cf::CLASS_MODPACKS,
            Kind::ResourcePack => cf::CLASS_RESOURCE_PACKS,
            Kind::DataPack => cf::CLASS_DATAPACKS,
            Kind::Shader => cf::CLASS_SHADERS,
        }
    }

    /// Instance sub-folder that holds this kind of file (mods use `mods`).
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Mod | Kind::Modpack => "mods",
            Kind::ResourcePack => "resourcepacks",
            Kind::DataPack => "datapacks",
            Kind::Shader => "shaderpacks",
        }
    }

    /// Mods and modpacks are tied to a mod loader; packs and shaders aren't.
    pub fn uses_loader(self) -> bool {
        matches!(self, Kind::Mod | Kind::Modpack)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl Sort {
    pub const ALL: [Sort; 5] = [Sort::Relevance, Sort::Downloads, Sort::Follows, Sort::Newest, Sort::Updated];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Relevance => "Relevance",
            Sort::Downloads => "Downloads",
            Sort::Follows => "Followers",
            Sort::Newest => "Date published",
            Sort::Updated => "Date updated",
        }
    }

    fn modrinth_index(self) -> &'static str {
        match self {
            Sort::Relevance => "relevance",
            Sort::Downloads => "downloads",
            Sort::Follows => "follows",
            Sort::Newest => "newest",
            Sort::Updated => "updated",
        }
    }

    fn curseforge_field(self) -> u32 {
        match self {
            Sort::Relevance => 1,
            Sort::Downloads => 6,
            Sort::Follows => 2,
            Sort::Newest => 11,
            Sort::Updated => 3,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub source: Source,
    /// CurseForge numeric id or Modrinth project id.
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub author: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub page_url: String,
    /// Category names, e.g. "optimization".
    pub categories: Vec<String>,
    /// Modrinth followers or CurseForge thumbs-up.
    pub follows: u64,
    /// RFC 3339 time of the last update.
    pub updated: String,
}

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub text: String,
    pub kind: Option<Kind>,
    pub game_version: Option<String>,
    pub loader: Option<LoaderKind>,
    pub page: u32,
    pub page_size: u32,
    pub curseforge: bool,
    pub modrinth: bool,
    pub sort: Sort,
    /// Modrinth category names; every one must match.
    pub categories: Vec<String>,
    pub client_side: bool,
    pub server_side: bool,
    pub open_source: bool,
}

impl Query {
    /// Category, environment and license filters only exist on Modrinth, so
    /// CurseForge is left out when any of them is set.
    pub fn modrinth_only(&self) -> bool {
        !self.categories.is_empty() || self.client_side || self.server_side || self.open_source
    }
}

pub struct SearchResult {
    pub hits: Vec<Hit>,
    /// Matches across both sources.
    pub total: u64,
    /// The larger source's match count; sets how many pages there are.
    pub page_total: u64,
    /// Per-source errors; a failure on one side doesn't hide the other.
    pub errors: Vec<String>,
}

/// Search both catalogues and interleave the results so neither source is
/// buried. The same project often exists on both; duplicates by title are
/// merged, preferring Modrinth (no API key needed, always downloadable).
pub fn search(q: &Query, cf_key: Option<&str>) -> SearchResult {
    let kind = q.kind.unwrap_or(Kind::Mod);
    let mut errors = Vec::new();
    let mut total = 0;
    let mut page_total = 0;
    let use_cf = q.curseforge && !q.modrinth_only();
    let loader = q.loader.filter(|_| kind.uses_loader());
    let (mr_hits, cf_hits) = std::thread::scope(|s| {
        let mr_job = q.modrinth.then(|| {
            s.spawn(|| {
                Modrinth::search(&mr::SearchQuery {
                    text: q.text.clone(),
                    project_type: Some(kind.mr()),
                    game_version: q.game_version.clone(),
                    loader,
                    offset: q.page * q.page_size,
                    limit: q.page_size,
                    index: if q.sort == Sort::Relevance && q.text.is_empty() { "" } else { q.sort.modrinth_index() },
                    categories: q.categories.clone(),
                    client_side: q.client_side,
                    server_side: q.server_side,
                    open_source: q.open_source,
                })
            })
        });
        let cf_job = match (use_cf, cf_key) {
            (true, Some(key)) => Some(s.spawn(move || {
                CurseForge::new(key).search(&cf::SearchQuery {
                    text: q.text.clone(),
                    class_id: kind.cf_class(),
                    game_version: q.game_version.clone(),
                    loader,
                    offset: q.page * q.page_size,
                    limit: q.page_size,
                    sort_field: if q.sort == Sort::Relevance && q.text.is_empty() {
                        2
                    } else {
                        q.sort.curseforge_field()
                    },
                })
            })),
            _ => None,
        };
        (mr_job.map(|j| j.join().expect("search thread")), cf_job.map(|j| j.join().expect("search thread")))
    });
    if use_cf && cf_key.is_none() {
        errors.push("CurseForge: add your API key in Settings to search CurseForge.".into());
    }

    let mut mr_list = Vec::new();
    match mr_hits {
        Some(Ok((hits, t))) => {
            total += t;
            page_total = page_total.max(t);
            mr_list = hits
                .into_iter()
                .map(|h| Hit {
                    source: Source::Modrinth,
                    page_url: mr::project_page(&h.slug),
                    id: h.project_id,
                    slug: h.slug,
                    title: h.title,
                    summary: h.description,
                    author: h.author,
                    downloads: h.downloads,
                    icon_url: h.icon_url,
                    categories: h
                        .display_categories
                        .into_iter()
                        .filter(|c| !LOADER_TAGS.contains(&c.as_str()))
                        .collect(),
                    follows: h.follows,
                    updated: h.date_modified,
                })
                .collect();
        }
        Some(Err(e)) => errors.push(format!("Modrinth: {e}")),
        None => {}
    }
    let mut cf_list = Vec::new();
    match cf_hits {
        Some(Ok((mods, t))) => {
            // CurseForge only pages through its first 10,000 results.
            let t = t.min(10_000);
            total += t;
            page_total = page_total.max(t);
            cf_list = mods
                .into_iter()
                .map(|m| Hit {
                    source: Source::CurseForge,
                    page_url: cf::project_page(&m),
                    id: m.id.to_string(),
                    slug: m.slug.clone(),
                    title: m.name.clone(),
                    summary: m.summary.clone(),
                    author: m.authors.first().map(|a| a.name.clone()).unwrap_or_default(),
                    downloads: m.download_count as u64,
                    icon_url: m.logo.as_ref().and_then(|l| l.thumbnail_url.clone()),
                    categories: m.categories.iter().map(|c| c.name.to_lowercase().replace(' ', "-")).collect(),
                    follows: m.thumbs_up_count as u64,
                    updated: m.date_modified.clone(),
                })
                .collect();
        }
        Some(Err(e)) => errors.push(format!("CurseForge: {e}")),
        None => {}
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut hits = Vec::new();
    let (mut a, mut b) = (mr_list.into_iter(), cf_list.into_iter());
    loop {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            break;
        }
        for h in [x, y].into_iter().flatten() {
            if seen.insert(normalize(&h.title)) {
                hits.push(h);
            }
        }
    }
    SearchResult { hits, total, page_total, errors }
}

/// Modrinth lists loaders among a project's categories; these aren't shown as tags.
const LOADER_TAGS: &[&str] = &[
    "fabric",
    "forge",
    "neoforge",
    "quilt",
    "iris",
    "optifine",
    "canvas",
    "vanilla",
    "minecraft",
    "datapack",
    "liteloader",
    "modloader",
    "rift",
    "babric",
    "bta-babric",
    "legacy-fabric",
    "ornithe",
    "nilloader",
    "java-agent",
    "bukkit",
    "paper",
    "spigot",
    "purpur",
    "folia",
    "sponge",
    "velocity",
    "bungeecord",
    "waterfall",
    "geyser",
];

fn normalize(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// What happened when installing something.
#[derive(Debug, Default)]
pub struct InstallReport {
    pub installed: Vec<String>,
    /// Mods the author doesn't allow third-party apps to download:
    /// (name, page URL) for the user to fetch by hand.
    pub manual: Vec<(String, String)>,
}

/// Install a mod (and its required dependencies) into an instance.
pub fn install_mod(inst: &mut Instance, hit: &Hit, cf_key: Option<&str>) -> Result<InstallReport> {
    let mut report = InstallReport::default();
    match hit.source {
        Source::Modrinth => install_modrinth(inst, &hit.id, &mut HashSet::new(), &mut report)?,
        Source::CurseForge => {
            let key = cf_key.ok_or_else(|| Error::Other("CurseForge API key not set".into()))?;
            let id: u64 = hit.id.parse().map_err(|_| Error::Other("bad CurseForge id".into()))?;
            install_curseforge(inst, &CurseForge::new(key), id, &mut HashSet::new(), &mut report)?;
        }
    }
    for m in inst.meta.mods.iter_mut() {
        let same = match (&m.source, hit.source) {
            (ModSource::Modrinth { project_id, .. }, Source::Modrinth) => *project_id == hit.id,
            (ModSource::CurseForge { project_id, .. }, Source::CurseForge) => project_id.to_string() == hit.id,
            _ => false,
        };
        if same {
            m.display_name = Some(hit.title.clone());
            m.icon_url = hit.icon_url.clone();
        }
    }
    inst.sync_mods_folder()?;
    inst.save()?;
    fetch_metadata(inst, cf_key);
    Ok(report)
}

/// Install a resource pack, data pack or shader into the instance's
/// `resourcepacks`, `datapacks` or `shaderpacks` folder. Returns the file name.
pub fn install_content(inst: &Instance, hit: &Hit, kind: Kind, cf_key: Option<&str>) -> Result<InstallReport> {
    let dir = inst.dir.join(kind.folder());
    let mc = inst.meta.minecraft_version.as_str();
    let mut report = InstallReport::default();
    match hit.source {
        Source::Modrinth => {
            let mut versions = Modrinth::project_versions(&hit.id, Some(mc), None)?;
            if versions.is_empty() {
                // Many packs aren't tagged for every version; fall back to the newest.
                versions = Modrinth::project_versions(&hit.id, None, None)?;
            }
            // Data packs are often published next to a mod build of the same project.
            if kind == Kind::DataPack {
                versions.sort_by_key(|v| !v.loaders.iter().any(|l| l == "datapack"));
            }
            let v = versions.first().ok_or_else(|| Error::Other(format!("{} has no files to download", hit.title)))?;
            let file = v.primary_file().ok_or_else(|| Error::Other("version has no files".into()))?;
            crate::http::download(&file.url, &dir.join(&file.filename), file.hashes.get("sha1").map(String::as_str))?;
            report.installed.push(file.filename.clone());
        }
        Source::CurseForge => {
            let key = cf_key.ok_or_else(|| Error::Other("CurseForge API key not set".into()))?;
            let id: u64 = hit.id.parse().map_err(|_| Error::Other("bad CurseForge id".into()))?;
            let api = CurseForge::new(key);
            let mut files = api.mod_files(id, Some(mc), None)?;
            if files.is_empty() {
                files = api.mod_files(id, None, None)?;
            }
            let f = files.into_iter().next().ok_or_else(|| Error::Other(format!("{} has no files", hit.title)))?;
            match &f.download_url {
                Some(url) => {
                    crate::http::download(url, &dir.join(&f.file_name), f.sha1())?;
                    report.installed.push(f.file_name.clone());
                }
                None => report.manual.push((hit.title.clone(), format!("{}/files/{}", hit.page_url, f.id))),
            }
        }
    }
    Ok(report)
}

fn already_has(inst: &Instance, src: &ModSource) -> bool {
    inst.meta.mods.iter().any(|m| match (&m.source, src) {
        (ModSource::CurseForge { project_id: a, .. }, ModSource::CurseForge { project_id: b, .. }) => a == b,
        (ModSource::Modrinth { project_id: a, .. }, ModSource::Modrinth { project_id: b, .. }) => a == b,
        _ => false,
    })
}

fn install_modrinth(
    inst: &mut Instance,
    project: &str,
    seen: &mut HashSet<String>,
    report: &mut InstallReport,
) -> Result<()> {
    if !seen.insert(project.to_string()) {
        return Ok(());
    }
    let versions =
        Modrinth::project_versions(project, Some(&inst.meta.minecraft_version), Some(inst.meta.loader.kind))?;
    let v = versions
        .first()
        .ok_or_else(|| Error::Other(format!("no version of {project} for this instance's Minecraft/loader")))?;
    let src = ModSource::Modrinth { project_id: v.project_id.clone(), version_id: v.id.clone() };
    if !already_has(inst, &src) {
        let file = v.primary_file().ok_or_else(|| Error::Other("version has no files".into()))?;
        crate::http::download(
            &file.url,
            &inst.mods_dir().join(&file.filename),
            file.hashes.get("sha1").map(String::as_str),
        )?;
        inst.meta.mods.retain(|m| m.file_name != file.filename);
        inst.meta.mods.push(ModEntry {
            file_name: file.filename.clone(),
            display_name: Some(if v.name.is_empty() { file.filename.clone() } else { v.name.clone() }),
            source: src,
            enabled: true,
            icon_url: None,
        });
        report.installed.push(file.filename.clone());
    }
    let deps: Vec<String> = v
        .dependencies
        .iter()
        .filter(|d| d.dependency_type == "required")
        .filter_map(|d| d.project_id.clone())
        .collect();
    for d in deps {
        install_modrinth(inst, &d, seen, report)?;
    }
    Ok(())
}

fn install_curseforge(
    inst: &mut Instance,
    api: &CurseForge,
    mod_id: u64,
    seen: &mut HashSet<u64>,
    report: &mut InstallReport,
) -> Result<()> {
    if !seen.insert(mod_id) {
        return Ok(());
    }
    let src_probe = ModSource::CurseForge { project_id: mod_id, file_id: 0 };
    let files = api.mod_files(mod_id, Some(&inst.meta.minecraft_version), Some(inst.meta.loader.kind))?;
    let f = files
        .into_iter()
        .next()
        .ok_or_else(|| Error::Other(format!("no file of CurseForge project {mod_id} for this instance")))?;
    if !already_has(inst, &src_probe) {
        match &f.download_url {
            Some(url) => {
                crate::http::download(url, &inst.mods_dir().join(&f.file_name), f.sha1())?;
                inst.meta.mods.retain(|m| m.file_name != f.file_name);
                inst.meta.mods.push(ModEntry {
                    file_name: f.file_name.clone(),
                    display_name: Some(f.display_name.clone()),
                    source: ModSource::CurseForge { project_id: mod_id, file_id: f.id },
                    enabled: true,
                    icon_url: None,
                });
                report.installed.push(f.file_name.clone());
            }
            None => {
                let m = api.get_mod(mod_id)?;
                report.manual.push((m.name.clone(), format!("{}/files/{}", cf::project_page(&m), f.id)));
            }
        }
    }
    for dep in f.required_deps().collect::<Vec<_>>() {
        install_curseforge(inst, api, dep, seen, report)?;
    }
    Ok(())
}

/// An available update for an installed mod.
#[derive(Debug, Clone)]
pub struct Update {
    pub file_name: String,
    pub title: String,
    pub new_file_name: String,
    pub new_label: String,
    target: UpdateTarget,
}

#[derive(Debug, Clone)]
enum UpdateTarget {
    Modrinth { project_id: String, version_id: String, url: String, sha1: Option<String> },
    CurseForge { project_id: u64, file_id: u64, url: Option<String>, sha1: Option<String> },
}

/// Look for newer compatible versions of every tracked mod.
pub fn check_updates(inst: &Instance, cf_key: Option<&str>) -> Result<Vec<Update>> {
    let mut out = Vec::new();
    let mc = inst.meta.minecraft_version.as_str();
    let loader = inst.meta.loader.kind;

    // Modrinth: one batched call keyed by the current file's SHA-1.
    let mut by_hash = Vec::new();
    for m in &inst.meta.mods {
        if let ModSource::Modrinth { .. } = m.source {
            let path =
                inst.mods_dir().join(if m.enabled { m.file_name.clone() } else { format!("{}.disabled", m.file_name) });
            if let Ok(h) = crate::http::sha1_file(&path) {
                by_hash.push((h, m));
            }
        }
    }
    let hashes: Vec<String> = by_hash.iter().map(|(h, _)| h.clone()).collect();
    let latest = Modrinth::latest_by_sha1(&hashes, mc, loader)?;
    for (h, m) in &by_hash {
        let Some(v) = latest.get(h) else { continue };
        let ModSource::Modrinth { version_id, .. } = &m.source else {
            continue;
        };
        if &v.id == version_id {
            continue;
        }
        let Some(f) = v.primary_file() else { continue };
        out.push(Update {
            file_name: m.file_name.clone(),
            title: m.title().to_string(),
            new_file_name: f.filename.clone(),
            new_label: v.version_number.clone(),
            target: UpdateTarget::Modrinth {
                project_id: v.project_id.clone(),
                version_id: v.id.clone(),
                url: f.url.clone(),
                sha1: f.hashes.get("sha1").cloned(),
            },
        });
    }

    // CurseForge: newest file per project for this game version + loader.
    if let Some(key) = cf_key {
        let api = CurseForge::new(key);
        for m in &inst.meta.mods {
            let ModSource::CurseForge { project_id, file_id } = m.source else {
                continue;
            };
            let files = api.mod_files(project_id, Some(mc), Some(loader))?;
            let Some(f) = files.into_iter().next() else {
                continue;
            };
            if f.id <= file_id {
                continue;
            }
            out.push(Update {
                file_name: m.file_name.clone(),
                title: m.title().to_string(),
                new_file_name: f.file_name.clone(),
                new_label: f.display_name.clone(),
                target: UpdateTarget::CurseForge {
                    project_id,
                    file_id: f.id,
                    sha1: f.sha1().map(str::to_string),
                    url: f.download_url.clone(),
                },
            });
        }
    }
    Ok(out)
}

/// Apply one update: download the new file, then remove the old one.
/// Returns Err with the page URL in the message if the author blocks
/// third-party downloads.
pub fn apply_update(inst: &mut Instance, u: &Update) -> Result<()> {
    let enabled = inst.meta.mods.iter().find(|m| m.file_name == u.file_name).map(|m| m.enabled).unwrap_or(true);
    let (url, sha1, source) = match &u.target {
        UpdateTarget::Modrinth { project_id, version_id, url, sha1 } => (
            url.clone(),
            sha1.clone(),
            ModSource::Modrinth { project_id: project_id.clone(), version_id: version_id.clone() },
        ),
        UpdateTarget::CurseForge { project_id, file_id, url, sha1 } => {
            let url = url.clone().ok_or_else(|| {
                Error::Other(format!(
                    "{} can only be downloaded from its CurseForge page: https://www.curseforge.com/projects/{project_id}",
                    u.title
                ))
            })?;
            (url, sha1.clone(), ModSource::CurseForge { project_id: *project_id, file_id: *file_id })
        }
    };
    let dest_name = if enabled { u.new_file_name.clone() } else { format!("{}.disabled", u.new_file_name) };
    crate::http::download(&url, &inst.mods_dir().join(&dest_name), sha1.as_deref())?;
    if u.new_file_name != u.file_name {
        let old = inst.mods_dir().join(if enabled { u.file_name.clone() } else { format!("{}.disabled", u.file_name) });
        let _ = std::fs::remove_file(old);
    }
    if let Some(m) = inst.meta.mods.iter_mut().find(|m| m.file_name == u.file_name) {
        m.file_name = u.new_file_name.clone();
        m.source = source;
    }
    inst.save()
}

/// Try to tie `Local` jars to a CurseForge or Modrinth project so they can be
/// updated. Returns how many were identified.
pub fn identify_local_mods(inst: &mut Instance, cf_key: Option<&str>) -> Result<usize> {
    let mut found = 0;
    let locals: Vec<(usize, std::path::PathBuf)> = inst
        .meta
        .mods
        .iter()
        .enumerate()
        .filter(|(_, m)| m.source == ModSource::Local)
        .map(|(i, m)| {
            (i, inst.mods_dir().join(if m.enabled { m.file_name.clone() } else { format!("{}.disabled", m.file_name) }))
        })
        .collect();
    if locals.is_empty() {
        return Ok(0);
    }

    let mut hashes = Vec::new();
    for (i, p) in &locals {
        if let Ok(h) = crate::http::sha1_file(p) {
            hashes.push((*i, h));
        }
    }
    let mr = Modrinth::versions_by_sha1(&hashes.iter().map(|(_, h)| h.clone()).collect::<Vec<_>>())?;
    for (i, h) in &hashes {
        if let Some(v) = mr.get(h) {
            inst.meta.mods[*i].source =
                ModSource::Modrinth { project_id: v.project_id.clone(), version_id: v.id.clone() };
            if inst.meta.mods[*i].display_name.is_none() && !v.name.is_empty() {
                inst.meta.mods[*i].display_name = Some(v.name.clone());
            }
            found += 1;
        }
    }

    if let Some(key) = cf_key {
        let mut fps = Vec::new();
        for (i, p) in &locals {
            if inst.meta.mods[*i].source != ModSource::Local {
                continue;
            }
            if let Ok(data) = std::fs::read(p) {
                fps.push((*i, crate::fingerprint::curseforge_fingerprint(&data)));
            }
        }
        let matches = CurseForge::new(key).match_fingerprints(&fps.iter().map(|(_, f)| *f).collect::<Vec<_>>())?;
        for (i, fp) in fps {
            if let Some(m) = matches.iter().find(|m| m.file.file_fingerprint == fp as u64) {
                inst.meta.mods[i].source = ModSource::CurseForge { project_id: m.file.mod_id, file_id: m.file.id };
                if inst.meta.mods[i].display_name.is_none() {
                    inst.meta.mods[i].display_name = Some(m.file.display_name.clone());
                }
                found += 1;
            }
        }
    }
    if found > 0 {
        inst.save()?;
    }
    Ok(found)
}

/// Download the mods listed in a CurseForge pack manifest. Files whose author
/// blocks third-party downloads are returned in `report.manual`.
pub fn fetch_curseforge_pack_files(
    inst: &mut Instance,
    pending: &[crate::curseforge::manifest::ManifestFile],
    cf_key: Option<&str>,
    mut progress: impl FnMut(usize, usize),
) -> Result<InstallReport> {
    let mut report = InstallReport::default();
    if pending.is_empty() {
        return Ok(report);
    }
    let key = cf_key.ok_or_else(|| {
        Error::Other("This pack needs CurseForge downloads; add your CurseForge API key in Settings.".into())
    })?;
    let api = CurseForge::new(key);
    let ids: Vec<u64> = pending.iter().map(|p| p.file_id).collect();
    let mut files = Vec::new();
    for chunk in ids.chunks(200) {
        files.extend(api.files(chunk)?);
    }
    let blocked: Vec<u64> = files.iter().filter(|f| f.download_url.is_none()).map(|f| f.mod_id).collect();
    let blocked_mods = api.mods(&blocked).unwrap_or_default();
    let total = files.len();
    for (i, f) in files.iter().enumerate() {
        progress(i, total);
        let dest = inst.mods_dir().join(&f.file_name);
        match &f.download_url {
            Some(url) => {
                if !dest.is_file() {
                    crate::http::download(url, &dest, f.sha1())?;
                }
                inst.meta.mods.retain(|m| m.file_name != f.file_name);
                inst.meta.mods.push(ModEntry {
                    file_name: f.file_name.clone(),
                    display_name: Some(f.display_name.clone()),
                    source: ModSource::CurseForge { project_id: f.mod_id, file_id: f.id },
                    enabled: true,
                    icon_url: None,
                });
                report.installed.push(f.file_name.clone());
            }
            None => {
                let page = blocked_mods
                    .iter()
                    .find(|m| m.id == f.mod_id)
                    .map(|m| format!("{}/files/{}", cf::project_page(m), f.id))
                    .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{}", f.mod_id));
                let name = blocked_mods
                    .iter()
                    .find(|m| m.id == f.mod_id)
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| f.file_name.clone());
                report.manual.push((name, page));
            }
        }
    }
    progress(total, total);
    inst.sync_mods_folder()?;
    inst.save()?;
    Ok(report)
}

/// Install a modpack from either catalogue into a new folder under `instances_root`.
pub fn install_modpack(
    hit: &Hit,
    instances_root: &std::path::Path,
    cf_key: Option<&str>,
    mut progress: impl FnMut(String),
) -> Result<(Instance, InstallReport)> {
    let target = unique_dir(instances_root, &hit.title);
    let tmp_dir = crate::paths::data_dir().join("downloads");
    match hit.source {
        Source::Modrinth => {
            progress("Fetching pack info".into());
            let versions = Modrinth::project_versions(&hit.id, None, None)?;
            let v = versions.first().ok_or_else(|| Error::Other("pack has no versions".into()))?;
            let f = v.primary_file().ok_or_else(|| Error::Other("pack version has no file".into()))?;
            let pack = tmp_dir.join(&f.filename);
            progress("Downloading pack".into());
            crate::http::download(&f.url, &pack, f.hashes.get("sha1").map(String::as_str))?;
            let imp = crate::modrinth::mrpack::import_mrpack(&pack, &target)?;
            let mut inst = imp.instance;
            inst.meta.origin = crate::instance::Origin::ModrinthPack {
                project_id: Some(hit.id.clone()),
                version_id: Some(v.id.clone()),
            };
            inst.meta.icon_url = hit.icon_url.clone();
            crate::modrinth::mrpack::fetch_pending(&imp.pending, |i, n| {
                progress(format!("Downloading files {i}/{n}"))
            })?;
            let _ = std::fs::remove_file(&pack);
            inst.sync_mods_folder()?;
            let _ = identify_local_mods(&mut inst, None);
            inst.save()?;
            Ok((inst, InstallReport::default()))
        }
        Source::CurseForge => {
            let key = cf_key.ok_or_else(|| Error::Other("CurseForge API key not set".into()))?;
            let api = CurseForge::new(key);
            let id: u64 = hit.id.parse().map_err(|_| Error::Other("bad CurseForge id".into()))?;
            progress("Fetching pack info".into());
            let files = api.mod_files(id, None, None)?;
            let f = files.first().ok_or_else(|| Error::Other("pack has no files".into()))?;
            let url = f.download_url.clone().ok_or_else(|| {
                Error::Other(format!("The author of {} doesn't allow downloads from other apps. Download the zip from {} and use Import pack.", hit.title, hit.page_url))
            })?;
            let pack = tmp_dir.join(&f.file_name);
            progress("Downloading pack".into());
            crate::http::download(&url, &pack, f.sha1())?;
            let imp = crate::curseforge::manifest::import_pack(&pack, &target)?;
            let mut inst = imp.instance;
            inst.meta.origin = crate::instance::Origin::CurseForgePack {
                project_id: Some(id),
                file_id: Some(f.id),
                version: Some(f.display_name.clone()),
            };
            inst.meta.icon_url = hit.icon_url.clone();
            let report = fetch_curseforge_pack_files(&mut inst, &imp.pending, Some(key), |i, n| {
                progress(format!("Downloading mods {i}/{n}"))
            })?;
            let _ = std::fs::remove_file(&pack);
            Ok((inst, report))
        }
    }
}

/// `root/name`, or `root/name (2)` etc. if taken. Strips characters Windows rejects.
pub fn unique_dir(root: &std::path::Path, name: &str) -> std::path::PathBuf {
    let clean: String =
        name.chars()
            .map(|c| {
                if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect();
    let clean = clean.trim().trim_end_matches('.').to_string();
    let clean = if clean.is_empty() { "Instance".to_string() } else { clean };
    let mut p = root.join(&clean);
    let mut n = 2;
    while p.exists() {
        p = root.join(format!("{clean} ({n})"));
        n += 1;
    }
    p
}

/// Fill in names and icons for mods that came from a catalogue but are
/// missing them (imported instances, dependencies, packs). Returns true if
/// anything changed. Failures are ignored: this is cosmetic.
pub fn fetch_metadata(inst: &mut Instance, cf_key: Option<&str>) -> bool {
    let mut changed = false;
    // 1. Icons the CurseForge app already recorded (no API key needed).
    let thumbs = crate::curseforge::instance_import::thumbnails(&inst.dir);
    if inst.meta.icon_url.as_deref().is_none_or(str::is_empty) {
        if let Some(icon) = thumbs.instance {
            inst.meta.icon_url = Some(icon);
            changed = true;
        }
    }
    for m in inst.meta.mods.iter_mut() {
        if m.icon_url.as_deref().is_none_or(str::is_empty) {
            if let Some(url) = thumbs.mods.get(&m.file_name) {
                m.icon_url = Some(url.clone());
                changed = true;
            }
        }
    }
    let mr_ids: Vec<String> = inst
        .meta
        .mods
        .iter()
        .filter(|m| m.icon_url.is_none())
        .filter_map(|m| match &m.source {
            ModSource::Modrinth { project_id, .. } => Some(project_id.clone()),
            _ => None,
        })
        .collect();
    for chunk in mr_ids.chunks(100) {
        if let Ok(projects) = Modrinth::projects(chunk) {
            for p in projects {
                for m in inst.meta.mods.iter_mut() {
                    if matches!(&m.source, ModSource::Modrinth { project_id, .. } if *project_id == p.id) {
                        m.display_name = Some(p.title.clone());
                        m.icon_url = Some(p.icon_url.clone().unwrap_or_default());
                        changed = true;
                    }
                }
            }
        }
    }
    if let Some(key) = cf_key {
        let cf_ids: Vec<u64> = inst
            .meta
            .mods
            .iter()
            .filter(|m| m.icon_url.is_none())
            .filter_map(|m| match m.source {
                ModSource::CurseForge { project_id, .. } => Some(project_id),
                _ => None,
            })
            .collect();
        let api = CurseForge::new(key);
        for chunk in cf_ids.chunks(200) {
            if let Ok(mods) = api.mods(chunk) {
                for p in mods {
                    for m in inst.meta.mods.iter_mut() {
                        if matches!(m.source, ModSource::CurseForge { project_id, .. } if project_id == p.id) {
                            m.display_name = Some(p.name.clone());
                            // Empty string = looked up, no icon (don't ask again).
                            m.icon_url =
                                Some(p.logo.as_ref().and_then(|l| l.thumbnail_url.clone()).unwrap_or_default());
                            changed = true;
                        }
                    }
                }
            }
        }
        // Pack icon for instances that came from a CurseForge modpack.
        if inst.meta.icon_url.is_none() {
            if let crate::instance::Origin::CurseForgePack { project_id: Some(id), .. } = inst.meta.origin {
                if let Ok(m) = api.get_mod(id) {
                    inst.meta.icon_url = Some(m.logo.and_then(|l| l.thumbnail_url).unwrap_or_default());
                    changed = true;
                }
            }
        }
    }
    // 3. Anything still without an icon (no CurseForge key, files added by
    // hand): look the jar up on Modrinth by its hash.
    let missing: Vec<(usize, String)> = inst
        .meta
        .mods
        .iter()
        .enumerate()
        .filter(|(_, m)| m.icon_url.is_none())
        .filter_map(|(i, m)| {
            let path = inst.dir.join("mods").join(if m.enabled {
                m.file_name.clone()
            } else {
                format!("{}.disabled", m.file_name)
            });
            crate::http::sha1_file(&path).ok().map(|h| (i, h))
        })
        .collect();
    let mut by_project: HashMap<String, Vec<usize>> = HashMap::new();
    for chunk in missing.chunks(200) {
        let hashes: Vec<String> = chunk.iter().map(|(_, h)| h.clone()).collect();
        let Ok(found) = Modrinth::versions_by_sha1(&hashes) else { continue };
        for (i, h) in chunk {
            if let Some(v) = found.get(h) {
                by_project.entry(v.project_id.clone()).or_default().push(*i);
            }
        }
    }
    let ids: Vec<String> = by_project.keys().cloned().collect();
    for chunk in ids.chunks(100) {
        if let Ok(projects) = Modrinth::projects(chunk) {
            for p in projects {
                for &i in by_project.get(&p.id).into_iter().flatten() {
                    let m = &mut inst.meta.mods[i];
                    if m.display_name.is_none() {
                        m.display_name = Some(p.title.clone());
                    }
                    m.icon_url = Some(p.icon_url.clone().unwrap_or_default());
                    changed = true;
                }
            }
        }
    }
    if changed {
        let _ = inst.save();
    }
    changed
}
