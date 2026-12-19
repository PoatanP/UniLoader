//! Client for the official CurseForge API (https://docs.curseforge.com).
//! Requires the user's own API key from https://console.curseforge.com.
//! Mods whose authors turned off third-party distribution return no
//! `downloadUrl`; UniLoader respects that and sends the user to the mod page.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::http::client;
use crate::loader::LoaderKind;

pub const BASE: &str = "https://api.curseforge.com";
pub const MINECRAFT_GAME_ID: u32 = 432;
pub const CLASS_MODS: u32 = 6;
pub const CLASS_MODPACKS: u32 = 4471;
pub const CLASS_RESOURCE_PACKS: u32 = 12;
pub const CLASS_SHADERS: u32 = 6552;
pub const CLASS_DATAPACKS: u32 = 6945;

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    data: T,
    #[serde(default)]
    pagination: Option<Pagination>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    pub index: u32,
    pub page_size: u32,
    pub result_count: u32,
    pub total_count: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfMod {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub download_count: f64,
    #[serde(default)]
    pub logo: Option<CfAsset>,
    #[serde(default)]
    pub links: Option<CfLinks>,
    #[serde(default)]
    pub authors: Vec<CfAuthor>,
    #[serde(default)]
    pub class_id: Option<u32>,
    #[serde(default)]
    pub allow_mod_distribution: Option<bool>,
    #[serde(default)]
    pub thumbs_up_count: f64,
    #[serde(default)]
    pub date_modified: String,
    #[serde(default)]
    pub categories: Vec<CfCategory>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CfCategory {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfAsset {
    #[serde(default)]
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfLinks {
    #[serde(default)]
    pub website_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CfAuthor {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFile {
    pub id: u64,
    pub mod_id: u64,
    #[serde(default)]
    pub display_name: String,
    pub file_name: String,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub file_date: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub hashes: Vec<CfHash>,
    #[serde(default)]
    pub dependencies: Vec<CfDependency>,
    #[serde(default)]
    pub file_fingerprint: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CfHash {
    pub value: String,
    /// 1 = SHA-1, 2 = MD5
    pub algo: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfDependency {
    pub mod_id: u64,
    /// 3 = required dependency
    pub relation_type: u32,
}

impl CfFile {
    pub fn sha1(&self) -> Option<&str> {
        self.hashes.iter().find(|h| h.algo == 1).map(|h| h.value.as_str())
    }
    pub fn required_deps(&self) -> impl Iterator<Item = u64> + '_ {
        self.dependencies.iter().filter(|d| d.relation_type == 3).map(|d| d.mod_id)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub text: String,
    pub class_id: u32,
    pub game_version: Option<String>,
    pub loader: Option<LoaderKind>,
    pub offset: u32,
    pub limit: u32,
    /// CurseForge sortField: 2 popularity, 3 last updated, 6 downloads, 11 released.
    pub sort_field: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FingerprintMatches {
    #[serde(default)]
    exact_matches: Vec<FingerprintMatch>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FingerprintMatch {
    pub id: u64,
    pub file: CfFile,
}

pub struct CurseForge {
    key: String,
}

impl CurseForge {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self { key: api_key.into() }
    }

    fn get<T: serde::de::DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<Envelope<T>> {
        let resp = client().get(format!("{BASE}{path}")).header("x-api-key", &self.key).query(query).send()?;
        check(resp)?.json().map_err(Into::into)
    }

    fn post<T: serde::de::DeserializeOwned>(&self, path: &str, body: &serde_json::Value) -> Result<Envelope<T>> {
        let resp = client().post(format!("{BASE}{path}")).header("x-api-key", &self.key).json(body).send()?;
        check(resp)?.json().map_err(Into::into)
    }

    /// Check that CurseForge accepts the key.
    pub fn verify(&self) -> Result<()> {
        self.get::<serde_json::Value>(&format!("/v1/games/{MINECRAFT_GAME_ID}"), &[]).map(|_| ())
    }

    pub fn search(&self, q: &SearchQuery) -> Result<(Vec<CfMod>, u64)> {
        let mut params = vec![
            ("gameId", MINECRAFT_GAME_ID.to_string()),
            ("classId", q.class_id.to_string()),
            ("searchFilter", q.text.clone()),
            ("sortField", if q.sort_field == 0 { 2 } else { q.sort_field }.to_string()),
            ("sortOrder", "desc".to_string()),
            ("index", q.offset.to_string()),
            ("pageSize", q.limit.clamp(1, 50).to_string()),
        ];
        if let Some(v) = &q.game_version {
            params.push(("gameVersion", v.clone()));
        }
        if let Some(id) = q.loader.and_then(LoaderKind::curseforge_id) {
            params.push(("modLoaderType", id.to_string()));
        }
        let env: Envelope<Vec<CfMod>> = self.get("/v1/mods/search", &params)?;
        let total = env.pagination.map(|p| p.total_count).unwrap_or(0);
        Ok((env.data, total))
    }

    pub fn get_mod(&self, id: u64) -> Result<CfMod> {
        Ok(self.get::<CfMod>(&format!("/v1/mods/{id}"), &[])?.data)
    }

    /// Files for a project, newest first, filtered to a game version/loader.
    pub fn mod_files(
        &self,
        mod_id: u64,
        game_version: Option<&str>,
        loader: Option<LoaderKind>,
    ) -> Result<Vec<CfFile>> {
        let mut params = vec![("pageSize", "50".to_string())];
        if let Some(v) = game_version {
            params.push(("gameVersion", v.to_string()));
        }
        if let Some(id) = loader.and_then(LoaderKind::curseforge_id) {
            params.push(("modLoaderType", id.to_string()));
        }
        let mut files = self.get::<Vec<CfFile>>(&format!("/v1/mods/{mod_id}/files"), &params)?.data;
        files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
        Ok(files)
    }

    pub fn files(&self, file_ids: &[u64]) -> Result<Vec<CfFile>> {
        if file_ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.post::<Vec<CfFile>>("/v1/mods/files", &serde_json::json!({ "fileIds": file_ids }))?.data)
    }

    pub fn mods(&self, mod_ids: &[u64]) -> Result<Vec<CfMod>> {
        if mod_ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.post::<Vec<CfMod>>("/v1/mods", &serde_json::json!({ "modIds": mod_ids }))?.data)
    }

    /// Identify local jars by fingerprint (see `crate::fingerprint`).
    pub fn match_fingerprints(&self, fingerprints: &[u32]) -> Result<Vec<FingerprintMatch>> {
        if fingerprints.is_empty() {
            return Ok(Vec::new());
        }
        let body = serde_json::json!({ "fingerprints": fingerprints });
        Ok(self.post::<FingerprintMatches>(&format!("/v1/fingerprints/{MINECRAFT_GAME_ID}"), &body)?.data.exact_matches)
    }
}

/// Website page for a project, used when a mod can't be downloaded via the API.
pub fn project_page(m: &CfMod) -> String {
    m.links
        .as_ref()
        .and_then(|l| l.website_url.clone())
        .unwrap_or_else(|| format!("https://www.curseforge.com/minecraft/mc-mods/{}", m.slug))
}

fn check(resp: reqwest::blocking::Response) -> Result<reqwest::blocking::Response> {
    match resp.status().as_u16() {
        200..=299 => Ok(resp),
        401 | 403 => Err(Error::Other(
            "CurseForge rejected the API key. Check it in Settings (get one at console.curseforge.com).".into(),
        )),
        code => Err(Error::Other(format!("CurseForge API returned HTTP {code}"))),
    }
}
