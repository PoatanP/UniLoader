//! UniLoader's desktop UI. `main.rs` puts it in a native window; the
//! `screenshot` example renders it headless for design review.

pub mod app;
pub mod background;
mod dialogs;
pub mod icons;
pub mod install;
pub mod jobs;
pub mod logo;
pub mod theme;

/// UniLoader's Windows taskbar identity (AppUserModelID).
pub const APP_USER_MODEL_ID: &str = "PoatanP.UniLoader";
