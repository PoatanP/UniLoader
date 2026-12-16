//! Java runtimes from Mojang's own runtime index, the same ones the official
//! launcher uses, so the right Java is picked per Minecraft version.

use std::collections::HashMap;
use std::path::PathBuf;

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
