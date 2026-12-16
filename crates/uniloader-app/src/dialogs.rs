//! Native file dialogs (absent in the headless screenshot build).

use std::path::PathBuf;

#[cfg(feature = "native")]
pub fn pick_pack() -> Option<PathBuf> {
    rfd::FileDialog::new().set_title("Import a modpack").add_filter("Modpack", &["zip", "mrpack"]).pick_file()
}

#[cfg(feature = "native")]
pub fn save_zip(name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_file_name(format!("{name}.zip")).add_filter("CurseForge modpack", &["zip"]).save_file()
}

#[cfg(feature = "native")]
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[cfg(not(feature = "native"))]
pub fn pick_pack() -> Option<PathBuf> {
    None
}

#[cfg(not(feature = "native"))]
pub fn save_zip(_name: &str) -> Option<PathBuf> {
    None
}

#[cfg(not(feature = "native"))]
pub fn pick_folder(_title: &str) -> Option<PathBuf> {
    None
}
