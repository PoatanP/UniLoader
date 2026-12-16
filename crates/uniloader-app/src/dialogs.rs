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

#[cfg(feature = "native")]
pub fn pick_java() -> Option<PathBuf> {
    let f = rfd::FileDialog::new().set_title("Select a Java executable");
    #[cfg(windows)]
    let f = f.add_filter("Java", &["exe"]);
    f.pick_file()
}

#[cfg(not(feature = "native"))]
pub fn pick_java() -> Option<PathBuf> {
    None
}

#[cfg(feature = "native")]
pub fn pick_background() -> Option<PathBuf> {
    use crate::background::{ANIM_EXTS, IMAGE_EXTS, VIDEO_EXTS};
    let all: Vec<&str> = IMAGE_EXTS.iter().chain(ANIM_EXTS).chain(VIDEO_EXTS).copied().collect();
    rfd::FileDialog::new()
        .set_title("Choose a background")
        .add_filter("Pictures, GIFs and videos", &all)
        .add_filter("Pictures", IMAGE_EXTS)
        .add_filter("GIFs", ANIM_EXTS)
        .add_filter("Videos (MP4, H.264)", VIDEO_EXTS)
        .pick_file()
}

#[cfg(not(feature = "native"))]
pub fn pick_background() -> Option<PathBuf> {
    None
}

#[cfg(feature = "native")]
pub fn pick_image() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a logo")
        .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico"])
        .pick_file()
}

#[cfg(not(feature = "native"))]
pub fn pick_image() -> Option<PathBuf> {
    None
}
