//! Install mod loaders into the shared game root and return the version id
//! to launch.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::version::{GameRoot, VersionJson};
use crate::error::{Error, IoCtx, Result};
use crate::http::client;
use crate::loader::{Loader, LoaderKind};

pub fn ensure_loader(
    root: &GameRoot,
    mc: &str,
    loader: &Loader,
    java: &Path,
    progress: &(dyn Fn(String) + Sync),
) -> Result<String> {
    match loader.kind {
        LoaderKind::Vanilla => Ok(mc.to_string()),
        LoaderKind::Fabric => profile_loader(
            root,
            format!("https://meta.fabricmc.net/v2/versions/loader/{mc}/{}/profile/json", loader.version),
            "Fabric",
            progress,
        ),
        LoaderKind::Quilt => profile_loader(
            root,
            format!("https://meta.quiltmc.org/v3/versions/loader/{mc}/{}/profile/json", loader.version),
            "Quilt",
            progress,
        ),
        LoaderKind::Forge | LoaderKind::NeoForge => installer_loader(root, mc, loader, java, progress),
    }
}

fn profile_loader(root: &GameRoot, url: String, name: &str, progress: &(dyn Fn(String) + Sync)) -> Result<String> {
    // Cache by URL so we don't re-fetch every launch.
    let cache = root.versions().join(".profiles").join(format!("{:x}.id", fxhash(&url)));
    if let Ok(id) = std::fs::read_to_string(&cache) {
        if root.version_json_path(id.trim()).is_file() {
            return Ok(id.trim().to_string());
        }
    }
    progress(format!("Getting {name} loader"));
    let v: VersionJson = client().get(&url).send()?.error_for_status()?.json()?;
    root.save_version(&v)?;
    std::fs::create_dir_all(cache.parent().unwrap()).at(&cache)?;
    std::fs::write(&cache, &v.id).at(&cache)?;
    Ok(v.id)
}

fn fxhash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn forge_candidates(mc: &str, loader: &Loader) -> Vec<String> {
    let v = &loader.version;
    match loader.kind {
        LoaderKind::NeoForge => vec![format!("neoforge-{v}"), format!("{mc}-forge-{v}"), format!("{mc}-neoforge-{v}")],
        _ => vec![format!("{mc}-forge-{v}"), format!("{mc}-forge{mc}-{v}"), format!("forge-{v}")],
    }
}

fn installer_url(mc: &str, loader: &Loader) -> String {
    let v = &loader.version;
    match loader.kind {
        // NeoForge for 1.20.1 was published under the old "forge" artifact.
        LoaderKind::NeoForge if mc == "1.20.1" => {
            format!("https://maven.neoforged.net/releases/net/neoforged/forge/{mc}-{v}/forge-{mc}-{v}-installer.jar")
        }
        LoaderKind::NeoForge => {
            format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{v}/neoforge-{v}-installer.jar")
        }
        _ => format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{mc}-{v}/forge-{mc}-{v}-installer.jar"),
    }
}

/// Forge and NeoForge need their official installer to run (it patches the
/// game jar). We run it headless against our game root.
fn installer_loader(
    root: &GameRoot,
    mc: &str,
    loader: &Loader,
    java: &Path,
    progress: &(dyn Fn(String) + Sync),
) -> Result<String> {
    let find = || forge_candidates(mc, loader).into_iter().find(|id| root.version_json_path(id).is_file());
    if let Some(id) = find() {
        return Ok(id);
    }
    let name = loader.kind.label();
    // Another launcher (CurseForge, the official one) may have installed this
    // exact loader already: reuse its files instead of running the installer.
    if let Some(id) = reuse_installed(root, &forge_candidates(mc, loader), &super::download::mirrors()) {
        return Ok(id);
    }
    progress(format!("Installing {name} {}", loader.version));
    // The installer refuses to run without a launcher profile file.
    let profiles = root.dir.join("launcher_profiles.json");
    if !profiles.is_file() {
        std::fs::create_dir_all(&root.dir).at(&root.dir)?;
        std::fs::write(&profiles, br#"{"profiles":{}}"#).at(&profiles)?;
    }
    // Make sure the vanilla files the installer patches exist.
    super::run::ensure_vanilla_client(root, mc, progress)?;

    let installer =
        root.dir.join("installers").join(format!("{}-{mc}-{}-installer.jar", name.to_lowercase(), loader.version));
    crate::http::download(&installer_url(mc, loader), &installer, None)?;
    let mut cmd = Command::new(java);
    cmd.arg("-jar").arg(&installer).arg("--installClient").arg(&root.dir).current_dir(&root.dir);
    hide_console(&mut cmd);
    let out = cmd.output().at(java)?;
    if !out.status.success() {
        let log = String::from_utf8_lossy(&out.stdout);
        let tail: Vec<&str> = log.lines().rev().take(8).collect();
        return Err(Error::Other(format!(
            "{name} installer failed:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        )));
    }
    find().ok_or_else(|| Error::Other(format!("{name} installed, but its version file wasn't where expected")))
}

/// Copy a Forge/NeoForge version another launcher installed into our root,
/// with the files its installer generated (libraries that have no download
/// URL). Returns None unless every such file is there.
fn reuse_installed(root: &GameRoot, ids: &[String], mirrors: &[PathBuf]) -> Option<String> {
    for m in mirrors {
        for id in ids {
            let json = m.join("versions").join(id).join(format!("{id}.json"));
            let Ok(text) = std::fs::read_to_string(&json) else { continue };
            let Ok(v) = serde_json::from_str::<VersionJson>(&text) else { continue };
            // Files only the installer can make, which we must copy over.
            let generated: Vec<String> = v
                .libraries
                .iter()
                .filter_map(|l| l.artifact())
                .filter(|(_, url, _, _)| url.is_empty())
                .map(|(path, ..)| path)
                .collect();
            if !generated.iter().all(|p| root.libraries().join(p).is_file() || m.join("libraries").join(p).is_file()) {
                continue;
            }
            for p in &generated {
                let to = root.libraries().join(p);
                if !to.is_file() {
                    if let Some(dir) = to.parent() {
                        std::fs::create_dir_all(dir).ok()?;
                    }
                    std::fs::copy(m.join("libraries").join(p), &to).ok()?;
                }
            }
            let dest = root.version_json_path(id);
            std::fs::create_dir_all(dest.parent()?).ok()?;
            std::fs::write(&dest, text).ok()?;
            return Some(id.clone());
        }
    }
    None
}

#[cfg(windows)]
pub(crate) fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn hide_console(_cmd: &mut Command) {}

/// Newest loader version for a Minecraft version (stable where the loader
/// marks it).
pub fn latest_version(kind: LoaderKind, mc: &str) -> Result<String> {
    #[derive(serde::Deserialize)]
    struct FabricEntry {
        loader: FabricLoader,
    }
    #[derive(serde::Deserialize)]
    struct FabricLoader {
        version: String,
        #[serde(default)]
        stable: Option<bool>,
    }
    let none = || Error::Other(format!("No {} version found for Minecraft {mc}", kind.label()));
    match kind {
        LoaderKind::Vanilla => Ok(String::new()),
        LoaderKind::Fabric | LoaderKind::Quilt => {
            let url = if kind == LoaderKind::Fabric {
                format!("https://meta.fabricmc.net/v2/versions/loader/{mc}")
            } else {
                format!("https://meta.quiltmc.org/v3/versions/loader/{mc}")
            };
            let list: Vec<FabricEntry> = client().get(url).send()?.error_for_status()?.json()?;
            list.iter()
                .find(|e| e.loader.stable.unwrap_or(true) && !e.loader.version.contains("beta"))
                .or(list.first())
                .map(|e| e.loader.version.clone())
                .ok_or_else(none)
        }
        LoaderKind::Forge => {
            #[derive(serde::Deserialize)]
            struct Promos {
                promos: std::collections::HashMap<String, String>,
            }
            let p: Promos = client()
                .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
                .send()?
                .error_for_status()?
                .json()?;
            p.promos
                .get(&format!("{mc}-recommended"))
                .or_else(|| p.promos.get(&format!("{mc}-latest")))
                .cloned()
                .ok_or_else(none)
        }
        LoaderKind::NeoForge => {
            #[derive(serde::Deserialize)]
            struct Versions {
                versions: Vec<String>,
            }
            let v: Versions = client()
                .get("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge")
                .send()?
                .error_for_status()?
                .json()?;
            // NeoForge 21.1.x is for Minecraft 1.21.1, 20.4.x for 1.20.4, etc.
            let rest = mc.strip_prefix("1.").ok_or_else(none)?;
            let prefix = if rest.contains('.') { format!("{rest}.") } else { format!("{rest}.0.") };
            let all: Vec<&String> = v.versions.iter().filter(|x| x.starts_with(&prefix)).collect();
            all.iter().rev().find(|x| !x.contains("beta")).or(all.last()).map(|s| s.to_string()).ok_or_else(none)
        }
    }
}
