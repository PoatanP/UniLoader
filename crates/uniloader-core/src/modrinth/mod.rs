//! Modrinth: API client (https://docs.modrinth.com) and `.mrpack` import.

pub mod api;
#[cfg(feature = "modrinth-app")]
pub mod app_import;
pub mod mrpack;
