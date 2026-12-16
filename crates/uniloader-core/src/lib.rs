//! Core logic for UniLoader: instances, content sources, pack formats.
//! The GUI crate stays thin and calls into this.

pub mod catalog;
pub mod curseforge;
pub mod error;
pub mod fingerprint;
pub mod http;
pub mod instance;
pub mod launch;
pub mod loader;
pub mod modrinth;
pub mod paths;

pub use error::{Error, Result};
