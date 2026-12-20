//! Reading a forge's releases JSON into downloadable releases.

use serde::Deserialize;

use super::{CatalogueError, Forge, Source};

/// A releases answer bigger than this is refused unread.
pub const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;
/// Releases kept from one answer, newest first as the forge lists them.
pub const MAX_RELEASES: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub asset_url: String,
    /// Bytes; `0` for a source tarball, whose size the forge does not state.
    pub size: u64,
    pub checksum_url: Option<String>,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// The URL to fetch for `source`'s newest releases.
pub fn releases_url(source: &Source) -> String {
    match source.forge {
        Forge::Github => format!(
            "https://api.github.com/repos/{}/releases?per_page=20",
            source.repo
        ),
        Forge::Gitlab => format!(
            "https://gitlab.com/api/v4/projects/{}/releases",
            source.repo.replace('/', "%2F")
        ),
    }
}

/// Keeps stable releases that have the asset `source` wants. GitLab answers are not read yet
/// (`Unsupported`): only the URL and the enum exist so a user catalogue can name it.
pub fn parse_releases(json: &[u8], source: &Source) -> Result<Vec<Release>, CatalogueError> {
    if source.forge == Forge::Gitlab {
        return Err(CatalogueError::Unsupported(Forge::Gitlab));
    }
    if json.len() > MAX_JSON_BYTES {
        return Err(CatalogueError::TooLarge {
            what: "releases JSON",
            len: json.len(),
            limit: MAX_JSON_BYTES,
        });
    }
    let raw: Vec<RawRelease> = serde_json::from_slice(json)?;
    let mut out = Vec::new();
    for r in raw {
        if r.draft || r.prerelease {
            continue;
        }
        let (asset_url, size) = if source.source_tarball {
            (
                format!(
                    "https://github.com/{}/archive/refs/tags/{}.tar.gz",
                    source.repo, r.tag_name
                ),
                0,
            )
        } else {
            match r.assets.iter().find(|a| source.asset.matches(&a.name)) {
                Some(a) => (a.browser_download_url.clone(), a.size),
                None => continue,
            }
        };
        let checksum_url = source.checksum.as_ref().and_then(|glob| {
            r.assets
                .iter()
                .find(|a| glob.matches(&a.name))
                .map(|a| a.browser_download_url.clone())
        });
        out.push(Release {
            tag: r.tag_name,
            asset_url,
            size,
            checksum_url,
        });
        if out.len() == MAX_RELEASES {
            break;
        }
    }
    Ok(out)
}
