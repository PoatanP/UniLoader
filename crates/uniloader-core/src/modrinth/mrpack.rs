//! Modrinth modpacks (`.mrpack`): `modrinth.index.json` + overrides.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, IoCtx, Result};
use crate::instance::{Instance, InstanceMeta, Origin};
use crate::loader::{Loader, LoaderKind};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub name: String,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub files: Vec<IndexFile>,
    pub dependencies: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexFile {
    pub path: String,
    #[serde(default)]
    pub hashes: HashMap<String, String>,
    #[serde(default)]
    pub downloads: Vec<String>,
    #[serde(default)]
    pub env: Option<HashMap<String, String>>,
}

impl IndexFile {
    pub fn client_side(&self) -> bool {
        self.env
            .as_ref()
            .and_then(|e| e.get("client"))
            .map(|v| v != "unsupported")
            .unwrap_or(true)
    }
}

/// A file to fetch into the instance after unpacking.
#[derive(Debug, Clone)]
pub struct PendingFile {
    pub dest: PathBuf,
    pub urls: Vec<String>,
    pub sha1: Option<String>,
}

pub struct MrpackImport {
    pub instance: Instance,
    pub pending: Vec<PendingFile>,
}

fn safe_relative(p: &str) -> Option<PathBuf> {
    let path = Path::new(p);
    if path.components().all(|c| matches!(c, Component::Normal(_))) {
        Some(path.to_path_buf())
    } else {
        None
    }
}

pub fn import_mrpack(pack: &Path, target_dir: &Path) -> Result<MrpackImport> {
    let mut zip = zip::ZipArchive::new(File::open(pack).at(pack)?)?;
    let index: Index = {
        let mut e = zip.by_name("modrinth.index.json")?;
        let mut buf = Vec::new();
        e.read_to_end(&mut buf).at(pack)?;
        serde_json::from_slice(&buf).map_err(|source| Error::Json {
            path: pack.into(),
            source,
        })?
    };
    std::fs::create_dir_all(target_dir).at(target_dir)?;

    // overrides first, then client-overrides on top.
    for prefix in ["overrides/", "client-overrides/"] {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let Some(rel) = entry.enclosed_name() else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let Some(inner) = rel.strip_prefix(prefix) else {
                continue;
            };
            if inner.is_empty() || entry.is_dir() {
                continue;
            }
            let out = target_dir.join(inner);
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).at(parent)?;
            }
            let mut f = File::create(&out).at(&out)?;
            std::io::copy(&mut entry, &mut f).at(&out)?;
        }
    }

    let deps = &index.dependencies;
    let minecraft_version = deps
        .get("minecraft")
        .cloned()
        .ok_or_else(|| Error::Other("mrpack has no minecraft dependency".into()))?;
    let loader = [
        ("neoforge", LoaderKind::NeoForge),
        ("forge", LoaderKind::Forge),
        ("fabric-loader", LoaderKind::Fabric),
        ("quilt-loader", LoaderKind::Quilt),
    ]
    .iter()
    .find_map(|(k, kind)| {
        deps.get(*k).map(|v| Loader {
            kind: *kind,
            version: v.clone(),
        })
    })
    .unwrap_or_else(Loader::vanilla);

    let pending = index
        .files
        .iter()
        .filter(|f| f.client_side())
        .filter_map(|f| {
            Some(PendingFile {
                dest: target_dir.join(safe_relative(&f.path)?),
                urls: f.downloads.clone(),
                sha1: f.hashes.get("sha1").cloned(),
            })
        })
        .collect();

    let meta = InstanceMeta {
        name: index.name.clone(),
        minecraft_version,
        loader,
        mods: Vec::new(),
        origin: Origin::ModrinthPack {
            project_id: None,
            version_id: Some(index.version_id.clone()).filter(|v| !v.is_empty()),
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
    Ok(MrpackImport { instance, pending })
}

/// Download pending files, trying each mirror URL in turn.
pub fn fetch_pending(files: &[PendingFile], mut progress: impl FnMut(usize, usize)) -> Result<()> {
    for (i, f) in files.iter().enumerate() {
        progress(i, files.len());
        if f.dest.is_file() {
            if let (Some(want), Ok(got)) = (&f.sha1, crate::http::sha1_file(&f.dest)) {
                if want.eq_ignore_ascii_case(&got) {
                    continue;
                }
            }
        }
        let mut last_err = None;
        for url in &f.urls {
            match crate::http::download(url, &f.dest, f.sha1.as_deref()) {
                Ok(()) => {
                    last_err = None;
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }
        if let Some(e) = last_err {
            return Err(e);
        }
    }
    progress(files.len(), files.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escaping_paths() {
        assert!(safe_relative("mods/a.jar").is_some());
        assert!(safe_relative("../evil.jar").is_none());
        assert!(safe_relative("/etc/passwd").is_none());
    }
}
