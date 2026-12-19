//! Launching the game: Microsoft sign-in, Java runtimes, vanilla + loader
//! version files, libraries, assets, and the final `java` command line.

pub mod auth;
pub mod download;
pub mod java;
pub mod loaders;
pub mod run;
pub mod version;

pub use run::{launch, prepare, LaunchOptions};
