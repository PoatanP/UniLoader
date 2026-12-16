use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::http::client;
use crate::loader::LoaderKind;

pub const BASE: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectType {
    Mod,
    Modpack,
    ResourcePack,
    DataPack,
    Shader,
}

impl ProjectType {
    pub fn facet(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Modpack => "modpack",
            Self::ResourcePack => "resourcepack",
            Self::DataPack => "datapack",
            Self::Shader => "shader",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub display_categories: Vec<String>,
    #[serde(default)]
    pub follows: u64,
    #[serde(default)]
    pub date_modified: String,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    hits: Vec<SearchHit>,
    total_hits: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    pub files: Vec<VersionFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub hashes: HashMap<String, String>,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Dependency {
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub version_id: Option<String>,
    pub dependency_type: String,
}

impl Version {
    pub fn primary_file(&self) -> Option<&VersionFile> {
        self.files.iter().find(|f| f.primary).or_else(|| self.files.first())
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub text: String,
    pub project_type: Option<ProjectType>,
    pub game_version: Option<String>,
    pub loader: Option<LoaderKind>,
    pub offset: u32,
    pub limit: u32,
    /// relevance, downloads, follows, newest or updated.
    pub index: &'static str,
    /// Every category must match.
    pub categories: Vec<String>,
    pub client_side: bool,
    pub server_side: bool,
    pub open_source: bool,
}

pub struct Modrinth;

impl Modrinth {
    pub fn search(q: &SearchQuery) -> Result<(Vec<SearchHit>, u64)> {
        let mut facets: Vec<Vec<String>> = Vec::new();
        if let Some(t) = q.project_type {
            facets.push(vec![format!("project_type:{}", t.facet())]);
        }
        if let Some(v) = &q.game_version {
            facets.push(vec![format!("versions:{v}")]);
        }
        if let Some(l) = q.loader.and_then(LoaderKind::modrinth_name) {
            facets.push(vec![format!("categories:{l}")]);
        }
        for c in &q.categories {
            facets.push(vec![format!("categories:{c}")]);
        }
        if q.client_side {
            facets.push(vec!["client_side:required".into(), "client_side:optional".into()]);
        }
        if q.server_side {
            facets.push(vec!["server_side:required".into(), "server_side:optional".into()]);
        }
        if q.open_source {
            facets.push(vec!["open_source:true".into()]);
        }
        let index = match q.index {
            "" if q.text.is_empty() => "downloads",
            "" => "relevance",
            i => i,
        };
        let mut params = vec![
            ("query", q.text.clone()),
            ("offset", q.offset.to_string()),
            ("limit", q.limit.clamp(1, 100).to_string()),
            ("index", index.to_string()),
        ];
        if !facets.is_empty() {
            params.push(("facets", serde_json::to_string(&facets).expect("json")));
        }
        let resp: SearchResponse = check(client().get(format!("{BASE}/search")).query(&params).send()?)?.json()?;
        Ok((resp.hits, resp.total_hits))
    }

    /// Versions of a project, newest first, filtered to a game version/loader.
    pub fn project_versions(
        project: &str,
        game_version: Option<&str>,
        loader: Option<LoaderKind>,
    ) -> Result<Vec<Version>> {
        let mut params = Vec::new();
        if let Some(v) = game_version {
            params.push(("game_versions", serde_json::to_string(&[v]).expect("json")));
        }
        if let Some(l) = loader.and_then(LoaderKind::modrinth_name) {
            params.push(("loaders", serde_json::to_string(&[l]).expect("json")));
        }
        let mut v: Vec<Version> =
            check(client().get(format!("{BASE}/project/{project}/version")).query(&params).send()?)?.json()?;
        v.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        Ok(v)
    }

    pub fn version(id: &str) -> Result<Version> {
        Ok(check(client().get(format!("{BASE}/version/{id}")).send()?)?.json()?)
    }

    /// Identify local files by SHA-1. Returns hash -> version.
    pub fn versions_by_sha1(hashes: &[String]) -> Result<HashMap<String, Version>> {
        if hashes.is_empty() {
            return Ok(HashMap::new());
        }
        let body = serde_json::json!({ "hashes": hashes, "algorithm": "sha1" });
        Ok(check(client().post(format!("{BASE}/version_files")).json(&body).send()?)?.json()?)
    }

    /// Latest compatible version for each SHA-1, used for updates.
    pub fn latest_by_sha1(
        hashes: &[String],
        game_version: &str,
        loader: LoaderKind,
    ) -> Result<HashMap<String, Version>> {
        if hashes.is_empty() {
            return Ok(HashMap::new());
        }
        let loaders: Vec<&str> = loader.modrinth_name().into_iter().collect();
        let body = serde_json::json!({
            "hashes": hashes,
            "algorithm": "sha1",
            "loaders": loaders,
            "game_versions": [game_version],
        });
        Ok(check(client().post(format!("{BASE}/version_files/update")).json(&body).send()?)?.json()?)
    }
}

pub fn project_page(slug: &str) -> String {
    format!("https://modrinth.com/project/{slug}")
}

fn check(resp: reqwest::blocking::Response) -> Result<reqwest::blocking::Response> {
    if resp.status().is_success() {
        Ok(resp)
    } else {
        Err(Error::Other(format!("Modrinth API returned HTTP {}", resp.status().as_u16())))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Project {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub icon_url: Option<String>,
}

impl Modrinth {
    /// Look up many projects at once (names and icons).
    pub fn projects(ids: &[String]) -> Result<Vec<Project>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = serde_json::to_string(ids).expect("json");
        Ok(check(client().get(format!("{BASE}/projects")).query(&[("ids", ids)]).send()?)?.json()?)
    }
}

/// A category tag, e.g. "optimization" for mods, with its SVG icon.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CategoryTag {
    pub name: String,
    pub project_type: String,
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub icon: String,
}

impl Modrinth {
    pub fn categories() -> Result<Vec<CategoryTag>> {
        Ok(check(client().get(format!("{BASE}/tag/category")).send()?)?.json()?)
    }
}
