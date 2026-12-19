use std::path::PathBuf;

/// Where UniLoader keeps its own config and library index.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("UNILOADER_DATA_DIR") {
        return PathBuf::from(d);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("UniLoader")
}

/// Shared game files (versions, libraries, assets, Java runtimes).
pub fn game_root_dir() -> PathBuf {
    data_dir().join("game")
}

/// Default folder for instances UniLoader creates itself.
pub fn default_instances_dir() -> PathBuf {
    data_dir().join("instances")
}

/// Likely locations of the CurseForge app's Minecraft instances folder.
/// The CurseForge app lets users move it, so the UI also offers a folder picker.
pub fn curseforge_instance_dir_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(home) = dirs::home_dir() {
        out.push(home.join("curseforge").join("minecraft").join("Instances"));
        out.push(home.join("Documents").join("Curse").join("Minecraft").join("Instances"));
    }
    if let Some(docs) = dirs::document_dir() {
        out.push(docs.join("Curse").join("Minecraft").join("Instances"));
    }
    out.dedup();
    out
}

pub fn find_curseforge_instance_dirs() -> Vec<PathBuf> {
    curseforge_instance_dir_candidates().into_iter().filter(|p| p.is_dir()).collect()
}

/// The CurseForge app's shared game files (versions, libraries, assets),
/// laid out like `.minecraft`, for reuse as a download mirror.
pub fn curseforge_install_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = curseforge_instance_dir_candidates()
        .into_iter()
        .filter_map(|d| d.parent().map(|p| p.join("Install")))
        .filter(|d| d.join("libraries").is_dir())
        .collect();
    out.dedup();
    out
}
