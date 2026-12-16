//! Mojang version JSON (also used by Fabric/Quilt/Forge/NeoForge profiles).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{read_json, write_json, Error, IoCtx, Result};
use crate::http::client;

pub const VERSION_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const LIBRARIES_BASE: &str = "https://libraries.minecraft.net/";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    #[serde(default)]
    pub inherits_from: Option<String>,
    #[serde(default)]
    pub main_class: Option<String>,
    #[serde(default)]
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub downloads: Option<HashMap<String, Download>>,
    #[serde(default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub java_version: Option<JavaVersion>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub jar: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Arg>,
    #[serde(default)]
    pub jvm: Vec<Arg>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Arg {
    Plain(String),
    Ruled { rules: Vec<Rule>, value: StrOrVec },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StrOrVec {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Download {
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<Download>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, Download>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    /// Maven repo base, used by Fabric/Quilt-style entries without `downloads`.
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

pub fn os_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

pub fn rules_allow(rules: &Option<Vec<Rule>>) -> bool {
    let Some(rules) = rules else { return true };
    let mut allowed = false;
    for r in rules {
        let mut matches = true;
        if let Some(os) = &r.os {
            if let Some(n) = &os.name {
                matches &= n == os_name();
            }
            if let Some(a) = &os.arch {
                matches &= (a == "x86") == cfg!(target_arch = "x86");
            }
        }
        // UniLoader enables no optional features (demo, quick play, ...).
        if let Some(f) = &r.features {
            matches &= f.values().all(|v| !v);
        }
        if matches {
            allowed = r.action == "allow";
        }
    }
    allowed
}

/// `group:artifact:version[:classifier]` -> relative maven path.
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let (group, artifact, version) = (parts[0], parts[1], parts[2]);
    let classifier = parts.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!("{}/{artifact}/{version}/{artifact}-{version}{classifier}.{ext}", group.replace('.', "/")))
}

impl Library {
    /// Key used to let child versions override parent libraries.
    pub fn key(&self) -> String {
        let p: Vec<&str> = self.name.split(':').collect();
        match p.len() {
            0..=2 => self.name.clone(),
            3 => format!("{}:{}", p[0], p[1]),
            _ => format!("{}:{}:{}", p[0], p[1], p[3]),
        }
    }

    /// The main artifact (path relative to libraries/, url, sha1, size).
    pub fn artifact(&self) -> Option<(String, String, Option<String>, Option<u64>)> {
        if let Some(a) = self.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
            let path = a.path.clone().or_else(|| maven_path(&self.name))?;
            if a.url.is_empty() {
                // Forge marks installer-generated files with an empty url.
                return Some((path, String::new(), a.sha1.clone(), a.size));
            }
            return Some((path, a.url.clone(), a.sha1.clone(), a.size));
        }
        if self.downloads.is_some() {
            return None;
        }
        let path = maven_path(&self.name)?;
        let base = self.url.clone().unwrap_or_else(|| LIBRARIES_BASE.to_string());
        let base = if base.ends_with('/') { base } else { format!("{base}/") };
        Some((path.clone(), format!("{base}{path}"), None, None))
    }

    /// Legacy natives jar for this OS, if any.
    pub fn native(&self) -> Option<Download> {
        let key = self.natives.as_ref()?.get(os_name())?.replace("${arch}", "64");
        let d = self.downloads.as_ref()?.classifiers.as_ref()?.get(&key)?.clone();
        let mut d = d;
        if d.path.is_none() {
            d.path = maven_path(&format!("{}:{key}", self.name));
        }
        Some(d)
    }
}

/// Merge a child version (e.g. Fabric) onto its parent (vanilla).
pub fn merge(child: VersionJson, parent: VersionJson) -> VersionJson {
    let mut libs = child.libraries.clone();
    let keys: std::collections::HashSet<String> = child.libraries.iter().map(Library::key).collect();
    libs.extend(parent.libraries.into_iter().filter(|l| !keys.contains(&l.key())));
    let arguments = match (child.arguments, parent.arguments) {
        (Some(c), Some(p)) => Some(Arguments {
            game: p.game.into_iter().chain(c.game).collect(),
            jvm: p.jvm.into_iter().chain(c.jvm).collect(),
        }),
        (c, p) => c.or(p),
    };
    VersionJson {
        id: child.id,
        inherits_from: None,
        main_class: child.main_class.or(parent.main_class),
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        arguments,
        libraries: libs,
        downloads: child.downloads.or(parent.downloads),
        asset_index: child.asset_index.or(parent.asset_index),
        assets: child.assets.or(parent.assets),
        java_version: child.java_version.or(parent.java_version),
        kind: child.kind.or(parent.kind),
        jar: child.jar.or(Some(parent.id)),
    }
}

#[derive(Debug, Deserialize)]
struct Manifest {
    versions: Vec<ManifestEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    id: String,
    url: String,
    #[serde(default)]
    sha1: Option<String>,
}

/// Shared game files: versions/, libraries/, assets/, runtimes/.
pub struct GameRoot {
    pub dir: PathBuf,
}

impl GameRoot {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
    pub fn versions(&self) -> PathBuf {
        self.dir.join("versions")
    }
    pub fn libraries(&self) -> PathBuf {
        self.dir.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.dir.join("assets")
    }
    pub fn version_json_path(&self, id: &str) -> PathBuf {
        self.versions().join(id).join(format!("{id}.json"))
    }

    /// Vanilla version JSON, fetched from Mojang once and cached.
    pub fn vanilla(&self, id: &str) -> Result<VersionJson> {
        let path = self.version_json_path(id);
        if path.is_file() {
            return read_json(&path);
        }
        let manifest: Manifest = client().get(VERSION_MANIFEST).send()?.error_for_status()?.json()?;
        let entry = manifest
            .versions
            .iter()
            .find(|v| v.id == id)
            .ok_or_else(|| Error::Other(format!("Minecraft {id} isn't in Mojang's version list")))?;
        crate::http::download(&entry.url, &path, entry.sha1.as_deref())?;
        read_json(&path)
    }

    pub fn save_version(&self, v: &VersionJson) -> Result<()> {
        let path = self.version_json_path(&v.id);
        std::fs::create_dir_all(path.parent().unwrap()).at(&path)?;
        write_json(&path, v)
    }

    pub fn load_version(&self, id: &str) -> Result<VersionJson> {
        read_json(&self.version_json_path(id))
    }

    /// Load a version and resolve its `inheritsFrom` chain.
    pub fn resolve(&self, id: &str) -> Result<VersionJson> {
        let v = if self.version_json_path(id).is_file() { self.load_version(id)? } else { self.vanilla(id)? };
        match v.inherits_from.clone() {
            Some(parent) => Ok(merge(v, self.resolve(&parent)?)),
            None => Ok(v),
        }
    }
}

pub fn path_exists(p: &Path) -> bool {
    p.exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.15.7").unwrap(),
            "net/fabricmc/fabric-loader/0.15.7/fabric-loader-0.15.7.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.1:natives-windows").unwrap(),
            "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1-natives-windows.jar"
        );
        assert_eq!(maven_path("a.b:c:1@zip").unwrap(), "a/b/c/1/c-1.zip");
    }

    #[test]
    fn rules() {
        let disallow_osx: Option<Vec<Rule>> =
            serde_json::from_str(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#).unwrap();
        assert_eq!(rules_allow(&disallow_osx), os_name() != "osx");
        let demo: Option<Vec<Rule>> =
            serde_json::from_str(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#).unwrap();
        assert!(!rules_allow(&demo));
    }

    #[test]
    fn child_overrides_parent_library() {
        let lib = |n: &str| Library { name: n.into(), downloads: None, url: None, rules: None, natives: None };
        let parent = VersionJson {
            id: "1.20.1".into(),
            libraries: vec![lib("org.ow2.asm:asm:9.3"), lib("a:b:1")],
            ..Default::default()
        };
        let child =
            VersionJson { id: "fabric".into(), libraries: vec![lib("org.ow2.asm:asm:9.6")], ..Default::default() };
        let m = merge(child, parent);
        let names: Vec<&str> = m.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["org.ow2.asm:asm:9.6", "a:b:1"]);
        assert_eq!(m.jar.as_deref(), Some("1.20.1"));
    }
}

/// Release versions, newest first, from Mojang's list.
pub fn minecraft_releases() -> Result<Vec<String>> {
    #[derive(Deserialize)]
    struct M {
        versions: Vec<E>,
    }
    #[derive(Deserialize)]
    struct E {
        id: String,
        #[serde(rename = "type")]
        kind: String,
    }
    let m: M = client().get(VERSION_MANIFEST).send()?.error_for_status()?.json()?;
    Ok(m.versions.into_iter().filter(|v| v.kind == "release").map(|v| v.id).collect())
}
