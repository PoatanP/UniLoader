//! Adopt folders made by the CurseForge app (`minecraftinstance.json`).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{read_json, Error, Result};
use crate::instance::{Instance, InstanceMeta, ModEntry, ModSource, Origin, META_FILE};
use crate::loader::Loader;

pub const CF_INSTANCE_FILE: &str = "minecraftinstance.json";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfInstance {
    name: Option<String>,
    game_version: Option<String>,
    base_mod_loader: Option<CfLoader>,
    #[serde(default)]
    installed_addons: Vec<CfAddon>,
    allocated_memory: Option<u32>,
    java_args_override: Option<String>,
    #[serde(rename = "projectID")]
    project_id: Option<u64>,
    #[serde(rename = "fileID")]
    file_id: Option<u64>,
    manifest: Option<CfInstanceManifest>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLoader {
    name: Option<String>,
    minecraft_version: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfAddon {
    #[serde(rename = "addonID")]
    addon_id: Option<u64>,
    name: Option<String>,
    installed_file: Option<CfInstalledFile>,
    file_name_on_disk: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfInstalledFile {
    id: Option<u64>,
    file_name: Option<String>,
    file_name_on_disk: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfInstanceManifest {
    version: Option<String>,
}

/// Is this folder a CurseForge app instance?
pub fn is_curseforge_instance(dir: &Path) -> bool {
    dir.join(CF_INSTANCE_FILE).is_file()
}

/// Find CurseForge instances directly under an `Instances` folder.
pub fn scan_instances_root(root: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> =
        rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir() && is_curseforge_instance(p)).collect();
    out.sort();
    out
}

/// Build UniLoader metadata for a CurseForge instance folder without moving any
/// files, and write `uniloader.json` next to `minecraftinstance.json`.
/// If the folder was already adopted, the existing UniLoader metadata is kept.
pub fn adopt(dir: &Path) -> Result<Instance> {
    if dir.join(META_FILE).is_file() {
        let mut inst = Instance::load(dir)?;
        if inst.sync_mods_folder()? {
            inst.save()?;
        }
        return Ok(inst);
    }
    let meta = read_meta(dir)?;
    let mut inst = Instance { dir: dir.to_path_buf(), meta };
    inst.sync_mods_folder()?;
    inst.save()?;
    Ok(inst)
}

/// Parse `minecraftinstance.json` into UniLoader metadata (no disk writes).
pub fn read_meta(dir: &Path) -> Result<InstanceMeta> {
    let cf: CfInstance = read_json(&dir.join(CF_INSTANCE_FILE))?;

    let loader = cf
        .base_mod_loader
        .as_ref()
        .and_then(|l| l.name.as_deref())
        .and_then(Loader::from_curseforge_id)
        .unwrap_or_else(Loader::vanilla);
    let minecraft_version = cf
        .game_version
        .clone()
        .or_else(|| cf.base_mod_loader.as_ref().and_then(|l| l.minecraft_version.clone()))
        .ok_or_else(|| Error::Other(format!("{}: no Minecraft version found", dir.display())))?;
    let name = cf
        .name
        .clone()
        .unwrap_or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());

    let mods_dir = dir.join("mods");
    let mut mods = Vec::new();
    for a in &cf.installed_addons {
        let Some(file) = &a.installed_file else {
            continue;
        };
        let disk_name =
            a.file_name_on_disk.clone().or_else(|| file.file_name_on_disk.clone()).or_else(|| file.file_name.clone());
        let Some(disk_name) = disk_name else { continue };
        // installedAddons also covers resource packs and shaders; only
        // track what lives in mods/.
        let base = disk_name.strip_suffix(".disabled").unwrap_or(&disk_name).to_string();
        let enabled = mods_dir.join(&base).is_file();
        let disabled = mods_dir.join(format!("{base}.disabled")).is_file();
        if !enabled && !disabled {
            continue;
        }
        let source = match (a.addon_id, file.id) {
            (Some(p), Some(f)) => ModSource::CurseForge { project_id: p, file_id: f },
            _ => ModSource::Local,
        };
        mods.push(ModEntry { file_name: base, display_name: a.name.clone(), source, enabled, icon_url: None });
    }

    let origin = if cf.project_id.is_some() || cf.manifest.is_some() {
        Origin::CurseForgePack {
            project_id: cf.project_id.filter(|&id| id != 0),
            file_id: cf.file_id.filter(|&id| id != 0),
            version: cf.manifest.and_then(|m| m.version),
        }
    } else {
        Origin::CurseForgeInstance { original_path: dir.to_path_buf() }
    };

    Ok(InstanceMeta {
        name,
        minecraft_version,
        loader,
        mods,
        origin,
        memory_mb: cf.allocated_memory.filter(|&m| m > 0),
        java_args: cf.java_args_override.filter(|s| !s.trim().is_empty()),
        java_path: None,
        icon_url: None,
        last_played: None,
        play_time_secs: 0,
    })
}

/// Icons recorded by the CurseForge app in `minecraftinstance.json`: the
/// instance image (custom picture or modpack logo) and each addon's logo,
/// keyed by the jar's file name. Works without an API key.
#[derive(Debug, Default)]
pub struct CfThumbnails {
    pub instance: Option<String>,
    pub mods: std::collections::HashMap<String, String>,
}

pub fn thumbnails(dir: &Path) -> CfThumbnails {
    let mut out = CfThumbnails::default();
    let Ok(v) = read_json::<serde_json::Value>(&dir.join(CF_INSTANCE_FILE)) else {
        return out;
    };
    let s =
        |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty()).map(String::from);
    // A picture the user picked in the CurseForge app wins over the pack logo.
    out.instance = s(&v, "profileImagePath")
        .filter(|p| Path::new(p).is_file())
        .or_else(|| v.get("installedModpack").and_then(|m| s(m, "thumbnailUrl")));
    if let Some(addons) = v.get("installedAddons").and_then(|a| a.as_array()) {
        for a in addons {
            let Some(url) = s(a, "thumbnailUrl") else { continue };
            let file = a.get("installedFile");
            let name = s(a, "fileNameOnDisk")
                .or_else(|| file.and_then(|f| s(f, "fileNameOnDisk")))
                .or_else(|| file.and_then(|f| s(f, "fileName")));
            if let Some(name) = name {
                let base = name.strip_suffix(".disabled").unwrap_or(&name).to_string();
                out.mods.insert(base, url);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::LoaderKind;

    #[test]
    fn adopts_curseforge_instance_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("My Pack");
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        std::fs::write(dir.join("mods/jei.jar"), b"jar").unwrap();
        std::fs::write(dir.join("mods/sodium.jar.disabled"), b"jar").unwrap();
        std::fs::write(dir.join("mods/handmade.jar"), b"jar").unwrap();
        // BOM + the shape the CurseForge app writes.
        let json = r#"{
            "name": "My Pack",
            "gameVersion": "1.20.1",
            "baseModLoader": { "name": "forge-47.2.0", "minecraftVersion": "1.20.1" },
            "allocatedMemory": 6144,
            "projectID": 0,
            "installedAddons": [
              { "addonID": 238222, "name": "Just Enough Items",
                "installedFile": { "id": 4712866, "fileName": "jei.jar" } },
              { "addonID": 394468, "name": "Sodium",
                "installedFile": { "id": 5000000, "fileName": "sodium.jar" },
                "fileNameOnDisk": "sodium.jar.disabled" },
              { "addonID": 1, "name": "Some Resource Pack",
                "installedFile": { "id": 2, "fileName": "pack.zip" } }
            ]
        }"#;
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(json.as_bytes());
        std::fs::write(dir.join(CF_INSTANCE_FILE), bytes).unwrap();

        let inst = adopt(&dir).unwrap();
        assert_eq!(inst.meta.name, "My Pack");
        assert_eq!(inst.meta.loader.kind, LoaderKind::Forge);
        assert_eq!(inst.meta.memory_mb, Some(6144));
        assert_eq!(inst.meta.mods.len(), 3);
        let jei = inst.meta.mods.iter().find(|m| m.file_name == "jei.jar").unwrap();
        assert_eq!(jei.source, ModSource::CurseForge { project_id: 238222, file_id: 4712866 });
        let sodium = inst.meta.mods.iter().find(|m| m.file_name == "sodium.jar").unwrap();
        assert!(!sodium.enabled);
        let hand = inst.meta.mods.iter().find(|m| m.file_name == "handmade.jar").unwrap();
        assert_eq!(hand.source, ModSource::Local);
        // Original files untouched, uniloader.json added.
        assert!(dir.join(CF_INSTANCE_FILE).is_file());
        assert!(dir.join(META_FILE).is_file());
        assert!(dir.join("mods/sodium.jar.disabled").is_file());
        // Re-adopting keeps existing metadata.
        let again = adopt(&dir).unwrap();
        assert_eq!(again.meta.mods.len(), 3);
    }

    #[test]
    fn reads_curseforge_thumbnails() {
        let tmp = tempfile::tempdir().unwrap();
        let json = r#"{"name":"P","installedModpack":{"thumbnailUrl":"https://x/pack.png"},
            "installedAddons":[{"addonID":1,"thumbnailUrl":"https://x/jei.png",
              "installedFile":{"id":2,"fileNameOnDisk":"jei.jar.disabled"}}]}"#;
        std::fs::write(tmp.path().join(CF_INSTANCE_FILE), json).unwrap();
        let t = thumbnails(tmp.path());
        assert_eq!(t.instance.as_deref(), Some("https://x/pack.png"));
        assert_eq!(t.mods.get("jei.jar").map(String::as_str), Some("https://x/jei.png"));
    }
}
