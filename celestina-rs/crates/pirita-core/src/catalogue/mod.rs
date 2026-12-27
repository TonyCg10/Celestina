//! Where runners and components come from: the catalogue of forge sources, their releases, what is installed and used.

mod defaults;
mod inventory;
mod release;
mod user;

pub use defaults::{defaults, merge, Source, MAX_USER_TOML};
pub use inventory::{
    detect, find_runner, unused, update_offer, usage, Offer, Roots, Runner, RunnerSource,
    MAX_ENTRIES_PER_ROOT,
};
pub use release::{parse_releases, releases_url, Release, MAX_JSON_BYTES, MAX_RELEASES};
pub use user::{append_source, merge_checked, validate_source, SourceError};

use serde::{Deserialize, Serialize};

/// Wine build family of a runner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Family {
    Proton,
    Wine,
}

/// What a source ships.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Kind {
    Runner(Family),
    Dxvk,
    Vkd3d,
    Nvapi,
    LatencyFlex,
    Winetricks,
}

/// Text that names no [`Kind`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown source kind {0:?}")]
pub struct InvalidKind(pub String);

impl TryFrom<String> for Kind {
    type Error = InvalidKind;
    fn try_from(text: String) -> Result<Self, InvalidKind> {
        Ok(match text.as_str() {
            "proton" => Kind::Runner(Family::Proton),
            "wine" => Kind::Runner(Family::Wine),
            "dxvk" => Kind::Dxvk,
            "vkd3d" => Kind::Vkd3d,
            "nvapi" => Kind::Nvapi,
            "latencyflex" => Kind::LatencyFlex,
            "winetricks" => Kind::Winetricks,
            _ => return Err(InvalidKind(text)),
        })
    }
}

impl From<Kind> for String {
    fn from(kind: Kind) -> String {
        match kind {
            Kind::Runner(Family::Proton) => "proton",
            Kind::Runner(Family::Wine) => "wine",
            Kind::Dxvk => "dxvk",
            Kind::Vkd3d => "vkd3d",
            Kind::Nvapi => "nvapi",
            Kind::LatencyFlex => "latencyflex",
            Kind::Winetricks => "winetricks",
        }
        .to_owned()
    }
}

/// Which forge hosts a source's releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    Github,
    Gitlab,
}

/// Digest algorithm of a source's checksum file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChecksumKind {
    Sha512,
    Sha256,
}

/// File-name pattern where `*` matches any run of characters (including none).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Glob(pub String);

impl Glob {
    pub fn new(pattern: &str) -> Self {
        Self(pattern.to_owned())
    }

    /// The whole of `text` must match; no other metacharacter exists.
    pub fn matches(&self, text: &str) -> bool {
        let mut parts = self.0.split('*');
        let first = parts.next().unwrap_or("");
        let Some(mut rest) = text.strip_prefix(first) else {
            return false;
        };
        let mut parts: Vec<&str> = parts.collect();
        let Some(last) = parts.pop() else {
            return rest.is_empty();
        };
        for part in parts {
            match rest.find(part) {
                Some(at) => rest = &rest[at + part.len()..],
                None => return false,
            }
        }
        rest.ends_with(last)
    }
}

/// Why the catalogue could not be built or a release list read.
#[derive(Debug, thiserror::Error)]
pub enum CatalogueError {
    #[error("{what} is {len} bytes, over the {limit} byte limit")]
    TooLarge {
        what: &'static str,
        len: usize,
        limit: usize,
    },
    #[error("invalid releases JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid catalogue.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("{0:?} releases are not read yet")]
    Unsupported(Forge),
}
