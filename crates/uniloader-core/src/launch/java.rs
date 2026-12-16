//! Java runtimes from Mojang's own runtime index, the same ones the official
//! launcher uses, so the right Java is picked per Minecraft version.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::download::{fetch_all, Job};
use super::version::GameRoot;
use crate::error::{Error, IoCtx, Result};
use crate::http::client;

const RUNTIME_INDEX: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Deserialize)]
struct RuntimeEntry {
    manifest: Ref,
    #[serde(default)]
    version: Option<RuntimeVersion>,
}

#[derive(Deserialize)]
struct RuntimeVersion {
    name: String,
}

#[derive(Deserialize)]
struct Ref {
    url: String,
}

#[derive(Deserialize)]
struct RuntimeManifest {
    files: HashMap<String, RuntimeFile>,
}

#[derive(Deserialize)]
struct RuntimeFile {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    downloads: Option<RawDownloads>,
}

#[derive(Deserialize)]
struct RawDownloads {
    raw: RawFile,
}

#[derive(Deserialize)]
struct RawFile {
    url: String,
    sha1: String,
    size: u64,
}

fn platform() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "aarch64") => "windows-arm64",
        ("windows", "x86") => "windows-x86",
        ("windows", _) => "windows-x64",
        ("macos", "aarch64") => "mac-os-arm64",
        ("macos", _) => "mac-os",
        (_, "x86") => "linux-i386",
        _ => "linux",
    }
}

/// Path of the java executable inside an installed runtime.
pub fn java_exe(root: &GameRoot, component: &str, console: bool) -> PathBuf {
    let base = root.dir.join("runtimes").join(component);
    if cfg!(windows) {
        base.join("bin").join(if console { "java.exe" } else { "javaw.exe" })
    } else if cfg!(target_os = "macos") {
        base.join("jre.bundle/Contents/Home/bin/java")
    } else {
        base.join("bin/java")
    }
}

/// Make sure the runtime `component` (e.g. `java-runtime-delta`) is installed.
pub fn ensure_runtime(root: &GameRoot, component: &str, progress: &(dyn Fn(String) + Sync)) -> Result<()> {
    let marker = root.dir.join("runtimes").join(format!("{component}.ok"));
    if marker.is_file() && java_exe(root, component, true).is_file() {
        return Ok(());
    }
    progress(format!("Getting Java ({component})"));
    let index: HashMap<String, HashMap<String, Vec<RuntimeEntry>>> =
        client().get(RUNTIME_INDEX).send()?.error_for_status()?.json()?;
    let entry = index
        .get(platform())
        .and_then(|p| p.get(component))
        .and_then(|v| v.first())
        .ok_or_else(|| Error::Other(format!("Mojang has no Java runtime {component} for {}", platform())))?;
    let manifest: RuntimeManifest = client().get(&entry.manifest.url).send()?.error_for_status()?.json()?;
    let base = root.dir.join("runtimes").join(component);
    let mut jobs = Vec::new();
    for (path, f) in &manifest.files {
        let dest = base.join(path);
        match f.kind.as_str() {
            "directory" => std::fs::create_dir_all(&dest).at(&dest)?,
            "file" => {
                if let Some(d) = &f.downloads {
                    jobs.push(Job {
                        url: d.raw.url.clone(),
                        dest,
                        sha1: Some(d.raw.sha1.clone()),
                        size: Some(d.raw.size),
                    });
                }
            }
            _ => {} // symlinks only matter on macOS/Linux bundles we don't target yet
        }
    }
    fetch_all(jobs, &|n, t| progress(format!("Getting Java {n}/{t}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (path, f) in &manifest.files {
            if f.kind == "file" && path.contains("bin/") {
                let p = base.join(path);
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
            }
        }
    }
    std::fs::write(&marker, b"").at(&marker)?;
    Ok(())
}

/// Which Mojang runtime component carries Java `major`, e.g. 21 -> java-runtime-delta.
pub fn component_for_major(major: u32) -> Result<String> {
    let index: HashMap<String, HashMap<String, Vec<RuntimeEntry>>> =
        client().get(RUNTIME_INDEX).send()?.error_for_status()?.json()?;
    let comps = index.get(platform()).ok_or_else(|| Error::Other(format!("no Java runtimes for {}", platform())))?;
    let mut found: Vec<&String> = comps
        .iter()
        .filter(|(_, v)| {
            v.first().and_then(|e| e.version.as_ref()).is_some_and(|ver| major_of(&ver.name) == Some(major))
        })
        .map(|(k, _)| k)
        .collect();
    found.sort();
    // Prefer the newest letter (e.g. gamma over beta for 17).
    found.last().map(|s| s.to_string()).ok_or_else(|| Error::Other(format!("Mojang has no Java {major} runtime")))
}

/// Download Mojang's runtime for Java `major` and return its java executable.
pub fn install_major(root: &GameRoot, major: u32, progress: &(dyn Fn(String) + Sync)) -> Result<PathBuf> {
    let component = component_for_major(major)?;
    ensure_runtime(root, &component, progress)?;
    Ok(java_exe(root, &component, false))
}

/// A Java installation found on this PC.
#[derive(Debug, Clone)]
pub struct JavaInstall {
    /// java(w) executable.
    pub path: PathBuf,
    pub major: u32,
    pub version: String,
}

/// "21.0.10" -> 21, "1.8.0_402" -> 8.
pub fn major_of(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '_', '+', '-']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "javaw.exe"
    } else {
        "java"
    }
}

/// Read the version of the Java whose executable is `exe` from its `release` file.
pub fn probe(exe: &Path) -> Option<JavaInstall> {
    if !exe.is_file() {
        return None;
    }
    let home = exe.parent()?.parent()?;
    let release = std::fs::read_to_string(home.join("release")).ok()?;
    let version = release
        .lines()
        .find_map(|l| l.strip_prefix("JAVA_VERSION="))
        .map(|v| v.trim().trim_matches('"').to_string())?;
    Some(JavaInstall { path: exe.to_path_buf(), major: major_of(&version)?, version })
}

/// Look for Java in the usual places: JAVA_HOME, PATH, common install
/// folders, and the runtimes other launchers (Minecraft, Modrinth,
/// CurseForge, Prism) and UniLoader itself downloaded.
pub fn detect(root: &GameRoot) -> Vec<JavaInstall> {
    let mut homes: Vec<PathBuf> = Vec::new();
    let mut children = |dir: PathBuf, depth: usize| {
        // Walk a few levels looking for folders that contain bin/java(w).
        let mut stack = vec![(dir, 0)];
        while let Some((d, n)) = stack.pop() {
            if d.join("bin").join(exe_name()).is_file() {
                homes.push(d);
                continue;
            }
            if n >= depth {
                continue;
            }
            if let Ok(rd) = std::fs::read_dir(&d) {
                for e in rd.flatten() {
                    if e.path().is_dir() {
                        stack.push((e.path(), n + 1));
                    }
                }
            }
        }
    };
    if let Some(h) = std::env::var_os("JAVA_HOME") {
        children(PathBuf::from(h), 0);
    }
    if let Some(path) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&path) {
            if let Some(home) = p.parent() {
                children(home.to_path_buf(), 0);
            }
        }
    }
    children(root.dir.join("runtimes"), 3);
    let home_dir = dirs::home_dir().unwrap_or_default();
    if cfg!(windows) {
        for pf in ["C:\\Program Files", "C:\\Program Files (x86)"] {
            for vendor in [
                "Java",
                "Eclipse Adoptium",
                "Zulu",
                "Microsoft",
                "BellSoft",
                "Amazon Corretto",
                "Semeru",
                "Eclipse Foundation",
            ] {
                children(Path::new(pf).join(vendor), 2);
            }
        }
        if let Some(appdata) = dirs::config_dir() {
            children(appdata.join("ModrinthApp").join("meta").join("java_versions"), 2);
            children(appdata.join(".minecraft").join("runtime"), 4);
            children(appdata.join("PrismLauncher").join("java"), 2);
        }
        children(home_dir.join("curseforge").join("minecraft").join("Install").join("runtime"), 4);
    } else {
        children(PathBuf::from("/usr/lib/jvm"), 1);
        children(home_dir.join(".minecraft").join("runtime"), 4);
    }
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<JavaInstall> = homes
        .into_iter()
        .filter_map(|h| probe(&h.join("bin").join(exe_name())))
        .filter(|j| seen.insert(std::fs::canonicalize(&j.path).unwrap_or_else(|_| j.path.clone())))
        .collect();
    out.sort_by(|a, b| b.major.cmp(&a.major).then(b.version.cmp(&a.version)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_java_majors() {
        assert_eq!(major_of("21.0.10"), Some(21));
        assert_eq!(major_of("1.8.0_402"), Some(8));
        assert_eq!(major_of("17"), Some(17));
        assert_eq!(major_of("25+36"), Some(25));
    }
}
