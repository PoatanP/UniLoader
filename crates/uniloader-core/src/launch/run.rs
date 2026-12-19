//! Prepare files and start the game.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde::Deserialize;

use super::auth::Account;
use super::download::{fetch_all, Job};
use super::java;
use super::loaders;
use super::version::{rules_allow, Arg, GameRoot, StrOrVec, VersionJson};
use crate::error::{read_json, Error, IoCtx, Result};
use crate::instance::Instance;

pub struct LaunchOptions {
    pub root: GameRoot,
    pub account: Account,
    pub default_memory_mb: u32,
    /// Java the user picked per major version; used instead of Mojang's runtime.
    pub java_overrides: std::collections::BTreeMap<u32, PathBuf>,
    /// JVM arguments for instances that don't set their own.
    pub default_java_args: String,
    pub window: Option<(u32, u32)>,
    pub fullscreen: bool,
}

#[derive(Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    is_virtual: bool,
    #[serde(default)]
    map_to_resources: bool,
}

#[derive(Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}

fn java_component(v: &VersionJson) -> String {
    v.java_version.as_ref().map(|j| j.component.clone()).unwrap_or_else(|| "jre-legacy".into())
}

/// Vanilla client jar + version json + its Java (used by Forge's installer too).
pub(crate) fn ensure_vanilla_client(
    root: &GameRoot,
    mc: &str,
    progress: &(dyn Fn(String) + Sync),
) -> Result<VersionJson> {
    let v = root.vanilla(mc)?;
    let jar = root.versions().join(mc).join(format!("{mc}.jar"));
    if let Some(d) = v.downloads.as_ref().and_then(|d| d.get("client")) {
        if !jar.is_file() {
            progress(format!("Downloading Minecraft {mc}"));
            crate::http::download(&d.url, &jar, d.sha1.as_deref())?;
        }
    }
    Ok(v)
}

fn library_jobs(root: &GameRoot, v: &VersionJson) -> (Vec<Job>, Vec<PathBuf>, Vec<PathBuf>) {
    let mut jobs = Vec::new();
    let mut classpath = Vec::new();
    let mut natives = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for lib in &v.libraries {
        if !rules_allow(&lib.rules) {
            continue;
        }
        if let Some(n) = lib.native() {
            if let Some(p) = &n.path {
                let dest = root.libraries().join(p);
                jobs.push(Job { url: n.url.clone(), dest: dest.clone(), sha1: n.sha1.clone(), size: n.size });
                natives.push(dest);
            }
        }
        if let Some((path, url, sha1, size)) = lib.artifact() {
            let dest = root.libraries().join(&path);
            if !url.is_empty() {
                jobs.push(Job { url, dest: dest.clone(), sha1, size });
            }
            if seen.insert(dest.clone()) {
                classpath.push(dest);
            }
        }
    }
    (jobs, classpath, natives)
}

fn extract_natives(jars: &[PathBuf], dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).at(dir)?;
    for jar in jars {
        let mut zip = zip::ZipArchive::new(File::open(jar).at(jar)?)?;
        for i in 0..zip.len() {
            let mut e = zip.by_index(i)?;
            let Some(name) = e.enclosed_name() else { continue };
            if e.is_dir() || name.starts_with("META-INF") {
                continue;
            }
            let out = dir.join(name);
            if out.exists() {
                continue;
            }
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).at(p)?;
            }
            let mut f = File::create(&out).at(&out)?;
            std::io::copy(&mut e, &mut f).at(&out)?;
        }
    }
    Ok(())
}

fn ensure_assets(
    root: &GameRoot,
    v: &VersionJson,
    game_dir: &Path,
    progress: &(dyn Fn(String) + Sync),
) -> Result<(String, PathBuf)> {
    let idx = v.asset_index.as_ref().ok_or_else(|| Error::Other("version has no asset index".into()))?;
    let idx_path = root.assets().join("indexes").join(format!("{}.json", idx.id));
    if !idx_path.is_file() {
        crate::http::download(&idx.url, &idx_path, idx.sha1.as_deref())?;
    }
    let index: AssetIndex = read_json(&idx_path)?;
    let objects = root.assets().join("objects");
    let jobs = index
        .objects
        .values()
        .map(|o| Job {
            url: format!("https://resources.download.minecraft.net/{}/{}", &o.hash[..2], o.hash),
            dest: objects.join(&o.hash[..2]).join(&o.hash),
            sha1: Some(o.hash.clone()),
            size: Some(o.size),
        })
        .collect();
    fetch_all(jobs, &|n, t| progress(format!("Downloading game assets {n}/{t}")))?;

    // Very old versions read loose files instead of the hashed store.
    let mut assets_dir = root.assets();
    if index.is_virtual || index.map_to_resources {
        let target = if index.map_to_resources {
            game_dir.join("resources")
        } else {
            root.assets().join("virtual").join(&idx.id)
        };
        for (name, o) in &index.objects {
            let dest = target.join(name);
            if !dest.exists() {
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p).at(p)?;
                }
                std::fs::copy(objects.join(&o.hash[..2]).join(&o.hash), &dest).at(&dest)?;
            }
        }
        if index.is_virtual {
            assets_dir = target;
        }
    }
    Ok((idx.id.clone(), assets_dir))
}

fn expand(args: &[Arg], vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = Vec::new();
    for a in args {
        let values: Vec<String> = match a {
            Arg::Plain(s) => vec![s.clone()],
            Arg::Ruled { rules, value } => {
                if !rules_allow(&Some(rules.clone())) {
                    continue;
                }
                match value {
                    StrOrVec::One(s) => vec![s.clone()],
                    StrOrVec::Many(v) => v.clone(),
                }
            }
        };
        out.extend(values.into_iter().map(|s| substitute(&s, vars)));
    }
    out
}

fn substitute(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

/// Install anything missing and start Minecraft for `inst`.
/// Everything a launch needs on disk: Java, the loader, libraries, natives
/// and assets. Returns (java, resolved version, classpath, natives dir,
/// asset index id, assets dir).
/// One preparation at a time: a background prepare and a Play click must not
/// download the same files at once. The second one waits, then finds the
/// work already done.
static PREPARE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[allow(clippy::type_complexity)]
fn prepare_files(
    inst: &Instance,
    root: &GameRoot,
    java_overrides: &std::collections::BTreeMap<u32, PathBuf>,
    progress: &(dyn Fn(String) + Sync),
) -> Result<(PathBuf, VersionJson, Vec<PathBuf>, PathBuf, String, PathBuf)> {
    let _one_at_a_time = match PREPARE_LOCK.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            progress("Finishing the background download…".into());
            PREPARE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
        }
    };
    let mc = &inst.meta.minecraft_version;
    let vanilla = ensure_vanilla_client(root, mc, progress)?;
    let component = java_component(&vanilla);
    let major = vanilla.java_version.as_ref().map(|j| j.major_version).unwrap_or(8);
    let picked = java_overrides.get(&major).filter(|p| p.is_file()).cloned();
    let game_dir = inst.dir.clone();

    // Game assets (thousands of small files) only need the vanilla version,
    // so fetch them alongside Java, the loader and libraries instead of after.
    let (prepared, assets) = std::thread::scope(|s| {
        let assets = s.spawn(|| ensure_assets(root, &vanilla, &game_dir, &|_| {}));
        let prepared = (|| -> Result<_> {
            let (java_console, java_game) = match picked {
                Some(p) => {
                    let console = if cfg!(windows) { p.with_file_name("java.exe") } else { p.clone() };
                    (if console.is_file() { console } else { p.clone() }, p)
                }
                None => {
                    java::ensure_runtime(root, &component, progress)?;
                    (java::java_exe(root, &component, true), java::java_exe(root, &component, false))
                }
            };
            let id = loaders::ensure_loader(root, mc, &inst.meta.loader, &java_console, progress)?;
            let v = root.resolve(&id)?;
            progress("Checking libraries".into());
            let (jobs, mut classpath, native_jars) = library_jobs(root, &v);
            fetch_all(jobs, &|n, t| progress(format!("Downloading libraries {n}/{t}")))?;
            // Modern Forge/NeoForge (BootstrapLauncher) load their own patched
            // Minecraft; the vanilla jar on the classpath only becomes a second
            // "minecraft" module and crashes the game, so leave it out.
            let bootstrap = v.main_class.as_deref().is_some_and(|m| m.starts_with("cpw.mods.bootstraplauncher"));
            if !bootstrap {
                classpath.push(game_jar(root, &v)?);
            }
            let natives_dir = root.dir.join("natives").join(&v.id);
            extract_natives(&native_jars, &natives_dir)?;
            Ok((java_game, v, classpath, natives_dir))
        })();
        if prepared.is_ok() && !assets.is_finished() {
            progress("Downloading game assets".into());
        }
        (prepared, assets.join().unwrap_or_else(|_| Err(Error::Other("asset download crashed".into()))))
    });
    let (java_game, v, classpath, natives_dir) = prepared?;
    let (asset_index, assets_dir) = assets?;
    Ok((java_game, v, classpath, natives_dir, asset_index, assets_dir))
}

/// Download and install everything an instance needs without starting it,
/// so the first Play is quick. Safe to call again; finished parts are skipped.
pub fn prepare(
    inst: &Instance,
    root: &GameRoot,
    java_overrides: &std::collections::BTreeMap<u32, PathBuf>,
    progress: &(dyn Fn(String) + Sync),
) -> Result<()> {
    prepare_files(inst, root, java_overrides, progress).map(|_| ())
}

pub fn launch(inst: &Instance, opts: &LaunchOptions, progress: &(dyn Fn(String) + Sync)) -> Result<Child> {
    let root = &opts.root;
    let game_dir = inst.dir.clone();
    let (java_game, v, classpath, natives_dir, asset_index, assets_dir) =
        prepare_files(inst, root, &opts.java_overrides, progress)?;

    let sep = if cfg!(windows) { ";" } else { ":" };
    let cp = classpath.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join(sep);
    let acc = &opts.account;
    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", acc.name.clone()),
        ("auth_uuid", acc.uuid.clone()),
        ("auth_access_token", acc.access_token.clone()),
        ("auth_session", format!("token:{}:{}", acc.access_token, acc.uuid)),
        ("auth_xuid", acc.xuid.clone()),
        ("clientid", String::new()),
        ("user_type", "msa".into()),
        ("user_properties", "{}".into()),
        ("version_name", v.id.clone()),
        ("version_type", v.kind.clone().unwrap_or_else(|| "release".into())),
        ("game_directory", game_dir.to_string_lossy().into_owned()),
        ("assets_root", assets_dir.to_string_lossy().into_owned()),
        ("game_assets", assets_dir.to_string_lossy().into_owned()),
        ("assets_index_name", asset_index),
        ("natives_directory", natives_dir.to_string_lossy().into_owned()),
        ("library_directory", root.libraries().to_string_lossy().into_owned()),
        ("classpath_separator", sep.into()),
        ("classpath", cp),
        ("launcher_name", "UniLoader".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
    ]);

    let memory = inst.meta.memory_mb.unwrap_or(opts.default_memory_mb).max(512);
    let mut args: Vec<String> = vec![format!("-Xmx{memory}M"), "-Xms512M".into()];
    let extra = inst.meta.java_args.as_deref().unwrap_or(&opts.default_java_args);
    args.extend(extra.split_whitespace().filter(|a| !a.starts_with("-Xmx")).map(String::from));
    match &v.arguments {
        Some(a) if !a.jvm.is_empty() => args.extend(expand(&a.jvm, &vars)),
        _ => {
            args.push(substitute("-Djava.library.path=${natives_directory}", &vars));
            args.push("-cp".into());
            args.push(vars["classpath"].clone());
        }
    }
    args.push(v.main_class.clone().ok_or_else(|| Error::Other("version has no main class".into()))?);
    match (&v.arguments, &v.minecraft_arguments) {
        (Some(a), _) if !a.game.is_empty() => args.extend(expand(&a.game, &vars)),
        (_, Some(legacy)) => args.extend(legacy.split_whitespace().map(|s| substitute(s, &vars))),
        _ => {}
    }
    if opts.fullscreen {
        args.push("--fullscreen".into());
    } else if let Some((w, h)) = opts.window {
        args.extend(["--width".into(), w.to_string(), "--height".into(), h.to_string()]);
    }

    let java_bin = inst.meta.java_path.clone().unwrap_or(java_game);
    let log_path = game_dir.join("logs").join("uniloader-launch.log");
    std::fs::create_dir_all(log_path.parent().unwrap()).at(&log_path)?;
    let log = File::create(&log_path).at(&log_path)?;
    let log2 = log.try_clone().at(&log_path)?;
    progress("Starting Minecraft".into());
    let mut cmd = Command::new(&java_bin);
    cmd.args(&args).current_dir(&game_dir).stdout(Stdio::from(log)).stderr(Stdio::from(log2));
    loaders::hide_console(&mut cmd);
    cmd.spawn().at(&java_bin)
}

/// The Minecraft jar for the classpath, named after the version being
/// launched (like the official launcher does). Forge and NeoForge list
/// `${version_name}.jar` in `-DignoreList` so the vanilla jar stays off the
/// module path; under its vanilla name (`1.21.1.jar`) it would be loaded as a
/// second `minecraft` module and the game fails with a ResolutionException.
fn game_jar(root: &GameRoot, v: &VersionJson) -> Result<PathBuf> {
    let jar_id = v.jar.clone().unwrap_or_else(|| v.id.clone());
    let src = root.versions().join(&jar_id).join(format!("{jar_id}.jar"));
    if jar_id == v.id {
        return Ok(src);
    }
    let dest = root.versions().join(&v.id).join(format!("{}.jar", v.id));
    let stale = match (std::fs::metadata(&src), std::fs::metadata(&dest)) {
        (Ok(a), Ok(b)) => a.len() != b.len(),
        _ => true,
    };
    if stale {
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).at(dir)?;
        }
        std::fs::copy(&src, &dest).at(&dest)?;
    }
    Ok(dest)
}
