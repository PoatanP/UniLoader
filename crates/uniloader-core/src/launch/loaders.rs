//! Install mod loaders into the shared game root and return the version id
//! to launch.

use std::path::Path;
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

#[cfg(windows)]
pub(crate) fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn hide_console(_cmd: &mut Command) {}
