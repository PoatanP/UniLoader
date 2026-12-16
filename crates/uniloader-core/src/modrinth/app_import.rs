//! Use instances made by the Modrinth App where they are. The app keeps its
//! instance list in a SQLite database (`app.db`); we read a copy of it, so a
//! running Modrinth App is never disturbed, and only add `uniloader.json` to
//! each instance folder, like the CurseForge import.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::error::{Error, IoCtx, Result};
use crate::instance::{Instance, InstanceMeta, Origin, META_FILE};
use crate::loader::{Loader, LoaderKind};

/// One Modrinth App instance ("profile").
#[derive(Debug, Clone)]
pub struct AppProfile {
    pub dir: PathBuf,
    pub name: String,
    pub game_version: String,
    pub loader: Loader,
    pub icon: Option<PathBuf>,
    pub last_played: Option<u64>,
    pub play_time_secs: u64,
    pub memory_mb: Option<u32>,
    pub java_path: Option<PathBuf>,
    pub linked_project: Option<String>,
    pub linked_version: Option<String>,
}

/// The Modrinth App's data folder (%APPDATA%\ModrinthApp on Windows), if present.
pub fn app_dir() -> Option<PathBuf> {
    let d = dirs::config_dir()?.join("ModrinthApp");
    d.join("app.db").is_file().then_some(d)
}

/// Folders laid out like a Minecraft game root inside the Modrinth App
/// (libraries, assets, versions), for reusing its downloads.
pub fn meta_dir() -> Option<PathBuf> {
    let d = data_root(&app_dir()?).join("meta");
    d.is_dir().then_some(d)
}

/// Settings can move the data to a custom folder; app.db stays put.
fn data_root(app: &Path) -> PathBuf {
    custom_dir(app).filter(|d| d.is_dir()).unwrap_or_else(|| app.to_path_buf())
}

fn custom_dir(app: &Path) -> Option<PathBuf> {
    let conn = open_copy(app).ok()?;
    conn.query_row("SELECT custom_dir FROM settings WHERE id = 0", [], |r| r.get::<_, Option<String>>(0))
        .ok()
        .flatten()
        .map(PathBuf::from)
}

/// Open a snapshot of app.db (plus its write-ahead log) in a temp folder.
fn open_copy(app: &Path) -> Result<Connection> {
    let tmp = std::env::temp_dir().join(format!("uniloader-modrinth-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).at(&tmp)?;
    for f in ["app.db", "app.db-wal", "app.db-shm"] {
        let src = app.join(f);
        if src.is_file() {
            std::fs::copy(&src, tmp.join(f)).at(&src)?;
        }
    }
    Connection::open_with_flags(tmp.join("app.db"), OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| Error::Other(format!("Couldn't read the Modrinth App database: {e}")))
}

fn loader_kind(name: &str) -> LoaderKind {
    match name {
        "forge" => LoaderKind::Forge,
        "neoforge" => LoaderKind::NeoForge,
        "fabric" => LoaderKind::Fabric,
        "quilt" => LoaderKind::Quilt,
        _ => LoaderKind::Vanilla,
    }
}

/// Every installed instance in the Modrinth App.
pub fn list_profiles(app: &Path) -> Result<Vec<AppProfile>> {
    let conn = open_copy(app)?;
    let profiles_dir = data_root(app).join("profiles");
    let mut stmt = conn
        .prepare(
            "SELECT path, name, icon_path, game_version, mod_loader, mod_loader_version, linked_project_id, \
             linked_version_id, last_played, submitted_time_played, recent_time_played, override_mc_memory_max, \
             override_java_path FROM profiles WHERE install_stage = 'installed' ORDER BY name",
        )
        .map_err(|e| Error::Other(format!("Modrinth App database: {e}")))?;
    let rows = stmt
        .query_map([], |r| {
            let path: String = r.get(0)?;
            let kind = loader_kind(&r.get::<_, String>(4)?);
            Ok(AppProfile {
                dir: profiles_dir.join(&path),
                name: r.get(1)?,
                icon: r.get::<_, Option<String>>(2)?.map(PathBuf::from).filter(|p| p.is_file()),
                game_version: r.get(3)?,
                loader: Loader {
                    kind,
                    version: if kind == LoaderKind::Vanilla {
                        String::new()
                    } else {
                        r.get::<_, Option<String>>(5)?.unwrap_or_default()
                    },
                },
                linked_project: r.get(6)?,
                linked_version: r.get(7)?,
                last_played: r.get::<_, Option<i64>>(8)?.map(|t| t.max(0) as u64),
                play_time_secs: (r.get::<_, i64>(9)? + r.get::<_, i64>(10)?).max(0) as u64,
                memory_mb: r.get::<_, Option<i64>>(11)?.map(|m| m as u32),
                java_path: r.get::<_, Option<String>>(12)?.map(PathBuf::from),
            })
        })
        .map_err(|e| Error::Other(format!("Modrinth App database: {e}")))?;
    Ok(rows.filter_map(|r| r.ok()).filter(|p| p.dir.is_dir()).collect())
}

/// Write `uniloader.json` into a Modrinth App instance folder (files stay put).
/// An instance adopted before keeps its UniLoader metadata.
pub fn adopt(p: &AppProfile) -> Result<Instance> {
    if p.dir.join(META_FILE).is_file() {
        return Instance::load(&p.dir);
    }
    let mut inst = Instance {
        dir: p.dir.clone(),
        meta: InstanceMeta {
            name: p.name.clone(),
            minecraft_version: p.game_version.clone(),
            loader: p.loader.clone(),
            mods: Vec::new(),
            origin: if p.linked_project.is_some() {
                Origin::ModrinthPack { project_id: p.linked_project.clone(), version_id: p.linked_version.clone() }
            } else {
                Origin::Created
            },
            memory_mb: p.memory_mb,
            java_args: None,
            java_path: p.java_path.clone().filter(|j| j.is_file()),
            icon_url: p.icon.as_ref().map(|i| i.to_string_lossy().into_owned()),
            last_played: p.last_played,
            play_time_secs: p.play_time_secs,
        },
    };
    inst.sync_mods_folder()?;
    inst.save()?;
    Ok(inst)
}

/// Java installs the Modrinth App registered (major version, path).
pub fn java_versions(app: &Path) -> Vec<(u32, PathBuf)> {
    let Ok(conn) = open_copy(app) else { return Vec::new() };
    let Ok(mut stmt) = conn.prepare("SELECT major_version, path FROM java_versions") else { return Vec::new() };
    stmt.query_map([], |r| Ok((r.get::<_, i64>(0)? as u32, PathBuf::from(r.get::<_, String>(1)?))))
        .map(|rows| rows.filter_map(|r| r.ok()).filter(|(_, p)| p.is_file()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_profiles_from_app_db() {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path();
        let conn = Connection::open(app.join("app.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE settings (id INTEGER, custom_dir TEXT);
             INSERT INTO settings VALUES (0, NULL);
             CREATE TABLE profiles (path TEXT, install_stage TEXT, name TEXT, icon_path TEXT, game_version TEXT,
               mod_loader TEXT, mod_loader_version TEXT, linked_project_id TEXT, linked_version_id TEXT,
               last_played INTEGER, submitted_time_played INTEGER, recent_time_played INTEGER,
               override_mc_memory_max INTEGER, override_java_path TEXT);
             INSERT INTO profiles VALUES ('Pack', 'installed', 'My Pack', NULL, '1.21.1', 'fabric', '0.18.4',
               'Jkb29YJU', 'DN77rBht', 1775511513, 0, 528, 16384, NULL);
             CREATE TABLE java_versions (major_version INTEGER, path TEXT);",
        )
        .unwrap();
        drop(conn);
        std::fs::create_dir_all(app.join("profiles/Pack/mods")).unwrap();
        std::fs::write(app.join("profiles/Pack/mods/sodium.jar"), b"x").unwrap();
        let profiles = list_profiles(app).unwrap();
        assert_eq!(profiles.len(), 1);
        let p = &profiles[0];
        assert_eq!(p.loader.kind, LoaderKind::Fabric);
        assert_eq!(p.play_time_secs, 528);
        let inst = adopt(p).unwrap();
        assert_eq!(inst.meta.mods.len(), 1);
        assert!(matches!(inst.meta.origin, Origin::ModrinthPack { .. }));
    }
}
