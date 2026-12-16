use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Vanilla,
    Forge,
    NeoForge,
    Fabric,
    Quilt,
}

impl LoaderKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Forge => "Forge",
            Self::NeoForge => "NeoForge",
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
        }
    }

    /// CurseForge `modLoaderType` numbers used by its API.
    pub fn curseforge_id(self) -> Option<u32> {
        match self {
            Self::Vanilla => None,
            Self::Forge => Some(1),
            Self::Fabric => Some(4),
            Self::Quilt => Some(5),
            Self::NeoForge => Some(6),
        }
    }

    /// Name Modrinth uses in its `loaders` facet.
    pub fn modrinth_name(self) -> Option<&'static str> {
        match self {
            Self::Vanilla => None,
            Self::Forge => Some("forge"),
            Self::Fabric => Some("fabric"),
            Self::Quilt => Some("quilt"),
            Self::NeoForge => Some("neoforge"),
        }
    }
}

/// A mod loader plus its version, e.g. Forge 47.2.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loader {
    pub kind: LoaderKind,
    /// Loader version without the Minecraft prefix; empty for vanilla.
    pub version: String,
}

impl Loader {
    pub fn vanilla() -> Self {
        Self {
            kind: LoaderKind::Vanilla,
            version: String::new(),
        }
    }

    /// Parse CurseForge loader ids such as `forge-47.2.0`, `neoforge-20.4.237`,
    /// `fabric-0.15.7` or `fabric-0.15.7-1.20.1` (the instance file form).
    pub fn from_curseforge_id(id: &str) -> Option<Self> {
        let (name, rest) = id.split_once('-')?;
        let kind = match name.to_ascii_lowercase().as_str() {
            "forge" => LoaderKind::Forge,
            "neoforge" => LoaderKind::NeoForge,
            "fabric" => LoaderKind::Fabric,
            "quilt" => LoaderKind::Quilt,
            _ => return None,
        };
        let version = match kind {
            // Fabric/Quilt instance ids append the game version; drop it.
            LoaderKind::Fabric | LoaderKind::Quilt => rest
                .split_once('-')
                .map(|(v, _)| v)
                .unwrap_or(rest)
                .to_string(),
            _ => rest.to_string(),
        };
        Some(Self { kind, version })
    }

    /// Format as a CurseForge modpack manifest loader id.
    pub fn to_curseforge_id(&self) -> Option<String> {
        let prefix = match self.kind {
            LoaderKind::Vanilla => return None,
            LoaderKind::Forge => "forge",
            LoaderKind::NeoForge => "neoforge",
            LoaderKind::Fabric => "fabric",
            LoaderKind::Quilt => "quilt",
        };
        Some(format!("{prefix}-{}", self.version))
    }

    pub fn label(&self) -> String {
        if self.kind == LoaderKind::Vanilla {
            "Vanilla".into()
        } else {
            format!("{} {}", self.kind.label(), self.version)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_curseforge_ids() {
        let f = Loader::from_curseforge_id("forge-47.2.0").unwrap();
        assert_eq!((f.kind, f.version.as_str()), (LoaderKind::Forge, "47.2.0"));
        let fa = Loader::from_curseforge_id("fabric-0.15.7-1.20.1").unwrap();
        assert_eq!(
            (fa.kind, fa.version.as_str()),
            (LoaderKind::Fabric, "0.15.7")
        );
        let n = Loader::from_curseforge_id("neoforge-20.4.237").unwrap();
        assert_eq!(n.to_curseforge_id().unwrap(), "neoforge-20.4.237");
        assert!(Loader::from_curseforge_id("vanilla").is_none());
    }
}
