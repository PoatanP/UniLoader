//! CurseForge modpack zips: `manifest.json` + `overrides/` folder.
//! This is the format the CurseForge app imports and exports, so packs made
//! here round-trip back into CurseForge and vice versa.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;

use crate::error::{Error, IoCtx, Result};
use crate::instance::{Instance, InstanceMeta, ModSource, Origin};
use crate::loader::Loader;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub minecraft: ManifestMinecraft,
    #[serde(default = "manifest_type")]
    pub manifest_type: String,
    #[serde(default = "one")]
    pub manifest_version: u32,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub files: Vec<ManifestFile>,
    #[serde(default = "overrides")]
    pub overrides: String,
}

fn manifest_type() -> String {
    "minecraftModpack".into()
}
fn one() -> u32 {
    1
}
fn overrides() -> String {
    "overrides".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestMinecraft {
    pub version: String,
    #[serde(default)]
    pub mod_loaders: Vec<ManifestLoader>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestLoader {
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    #[serde(rename = "projectID")]
    pub project_id: u64,
    #[serde(rename = "fileID")]
    pub file_id: u64,
    #[serde(default = "yes")]
    pub required: bool,
}

fn yes() -> bool {
    true
}

impl Manifest {
    pub fn loader(&self) -> Loader {
        self.minecraft
            .mod_loaders
            .iter()
            .find(|l| l.primary)
            .or_else(|| self.minecraft.mod_loaders.first())
            .and_then(|l| Loader::from_curseforge_id(&l.id))
            .unwrap_or_else(Loader::vanilla)
    }
}

pub fn read_manifest(zip_path: &Path) -> Result<Manifest> {
    let mut zip = zip::ZipArchive::new(File::open(zip_path).at(zip_path)?)?;
    let mut entry = zip.by_name("manifest.json")?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).at(zip_path)?;
    let buf = buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&buf);
    serde_json::from_slice(buf).map_err(|source| Error::Json {
        path: zip_path.into(),
        source,
    })
}

/// Result of unpacking a pack: the new instance plus the CurseForge files
/// that still need to be downloaded into `mods/`.
pub struct PackImport {
    pub instance: Instance,
    pub pending: Vec<ManifestFile>,
}

/// Unpack a CurseForge modpack zip into `target_dir` (created if missing).
/// Overrides are extracted; mod downloads are returned as `pending`.
pub fn import_pack(zip_path: &Path, target_dir: &Path) -> Result<PackImport> {
    let manifest = read_manifest(zip_path)?;
    std::fs::create_dir_all(target_dir).at(target_dir)?;

    let mut zip = zip::ZipArchive::new(File::open(zip_path).at(zip_path)?)?;
    let prefix = format!("{}/", manifest.overrides.trim_end_matches('/'));
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        // enclosed_name rejects absolute paths and `..` (zip-slip).
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let Some(inner) = rel_str.strip_prefix(&prefix) else {
            continue;
        };
        if inner.is_empty() {
            continue;
        }
        let out = target_dir.join(inner);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).at(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let mut f = File::create(&out).at(&out)?;
        std::io::copy(&mut entry, &mut f).at(&out)?;
    }

    let meta = InstanceMeta {
        name: manifest.name.clone(),
        minecraft_version: manifest.minecraft.version.clone(),
        loader: manifest.loader(),
        mods: Vec::new(),
        origin: Origin::CurseForgePack {
            project_id: None,
            file_id: None,
            version: Some(manifest.version.clone()).filter(|v| !v.is_empty()),
        },
        memory_mb: None,
        java_args: None,
        java_path: None,
    };
    let mut instance = Instance {
        dir: target_dir.to_path_buf(),
        meta,
    };
    instance.sync_mods_folder()?;
    instance.save()?;
    Ok(PackImport {
        instance,
        pending: manifest.files,
    })
}

/// Folders (relative to the instance) included as overrides by default.
pub const DEFAULT_OVERRIDES: &[&str] = &[
    "config",
    "defaultconfigs",
    "kubejs",
    "scripts",
    "resourcepacks",
    "shaderpacks",
    "options.txt",
];

pub struct ExportOptions {
    pub version: String,
    pub author: String,
    /// Paths relative to the instance folder to copy into `overrides/`.
    pub include: Vec<PathBuf>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            version: "1.0.0".into(),
            author: String::new(),
            include: DEFAULT_OVERRIDES.iter().map(PathBuf::from).collect(),
        }
    }
}

/// Write a CurseForge-compatible modpack zip. CurseForge-sourced mods are
/// referenced by id; everything else in `mods/` is bundled in overrides.
pub fn export_pack(inst: &Instance, out_path: &Path, opts: &ExportOptions) -> Result<Manifest> {
    let mut files = Vec::new();
    let mut bundled_mods = Vec::new();
    for m in &inst.meta.mods {
        if !m.enabled {
            continue;
        }
        match m.source {
            ModSource::CurseForge {
                project_id,
                file_id,
            } => files.push(ManifestFile {
                project_id,
                file_id,
                required: true,
            }),
            _ => bundled_mods.push(m.file_name.clone()),
        }
    }
    let loader = &inst.meta.loader;
    let manifest = Manifest {
        minecraft: ManifestMinecraft {
            version: inst.meta.minecraft_version.clone(),
            mod_loaders: loader
                .to_curseforge_id()
                .map(|id| vec![ManifestLoader { id, primary: true }])
                .unwrap_or_default(),
        },
        manifest_type: manifest_type(),
        manifest_version: 1,
        name: inst.meta.name.clone(),
        version: opts.version.clone(),
        author: opts.author.clone(),
        files,
        overrides: overrides(),
    };

    let file = File::create(out_path).at(out_path)?;
    let mut zip = zip::ZipWriter::new(file);
    let o = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("manifest.json", o)?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest).expect("serializable"))
        .at(out_path)?;

    for name in &bundled_mods {
        add_file(
            &mut zip,
            &inst.mods_dir().join(name),
            &format!("overrides/mods/{name}"),
            o,
        )?;
    }
    for rel in &opts.include {
        let src = inst.dir.join(rel);
        if src.is_file() {
            add_file(&mut zip, &src, &zip_name("overrides", rel), o)?;
        } else if src.is_dir() {
            for e in walkdir::WalkDir::new(&src)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if !e.file_type().is_file() {
                    continue;
                }
                let rel_file = e.path().strip_prefix(&inst.dir).expect("inside instance");
                add_file(&mut zip, e.path(), &zip_name("overrides", rel_file), o)?;
            }
        }
    }
    zip.finish()?;
    Ok(manifest)
}

fn zip_name(prefix: &str, rel: &Path) -> String {
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    format!("{prefix}/{}", parts.join("/"))
}

fn add_file<W: Write + std::io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    src: &Path,
    name: &str,
    o: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(name, o)?;
    let mut f = File::open(src).at(src)?;
    std::io::copy(&mut f, zip).at(src)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::ModEntry;
    use crate::loader::LoaderKind;

    #[test]
    fn export_then_import_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(src.join("mods")).unwrap();
        std::fs::create_dir_all(src.join("config/sub")).unwrap();
        std::fs::write(src.join("mods/jei.jar"), b"jei").unwrap();
        std::fs::write(src.join("mods/mine.jar"), b"mine").unwrap();
        std::fs::write(src.join("config/sub/a.toml"), b"x=1").unwrap();
        std::fs::create_dir_all(src.join("saves/world")).unwrap();
        std::fs::write(src.join("saves/world/level.dat"), b"w").unwrap();

        let inst = Instance {
            dir: src.clone(),
            meta: InstanceMeta {
                name: "Test Pack".into(),
                minecraft_version: "1.20.1".into(),
                loader: Loader {
                    kind: LoaderKind::Forge,
                    version: "47.2.0".into(),
                },
                mods: vec![
                    ModEntry {
                        file_name: "jei.jar".into(),
                        display_name: Some("JEI".into()),
                        source: ModSource::CurseForge {
                            project_id: 238222,
                            file_id: 4712866,
                        },
                        enabled: true,
                    },
                    ModEntry {
                        file_name: "mine.jar".into(),
                        display_name: None,
                        source: ModSource::Local,
                        enabled: true,
                    },
                ],
                origin: Origin::Created,
                memory_mb: None,
                java_args: None,
                java_path: None,
            },
        };
        let zip_path = tmp.path().join("pack.zip");
        let m = export_pack(&inst, &zip_path, &ExportOptions::default()).unwrap();
        assert_eq!(m.files.len(), 1);
        assert_eq!(m.minecraft.mod_loaders[0].id, "forge-47.2.0");

        let dst = tmp.path().join("dst");
        let imp = import_pack(&zip_path, &dst).unwrap();
        assert_eq!(
            imp.pending,
            vec![ManifestFile {
                project_id: 238222,
                file_id: 4712866,
                required: true
            }]
        );
        assert_eq!(imp.instance.meta.loader.kind, LoaderKind::Forge);
        assert!(dst.join("mods/mine.jar").is_file());
        assert!(dst.join("config/sub/a.toml").is_file());
        assert!(
            !dst.join("saves").exists(),
            "worlds are not exported by default"
        );
    }
}
