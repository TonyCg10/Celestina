//! Built-in forge sources and the user's catalogue.toml merge.

use serde::{Deserialize, Serialize};

use super::{CatalogueError, ChecksumKind, Family, Forge, Glob, Kind};

/// Cap on `~/.config/pirita/catalogue.toml`.
pub const MAX_USER_TOML: usize = 64 * 1024;

/// One place releases come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub name: String,
    pub kind: Kind,
    pub forge: Forge,
    /// `owner/project`.
    pub repo: String,
    /// Pattern of the file to download among a release's assets.
    pub asset: Glob,
    /// Pattern of the checksum file, when the release ships one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<Glob>,
    #[serde(default = "default_checksum_kind")]
    pub checksum_kind: ChecksumKind,
    /// The release has no asset: download the tag's source tarball (winetricks).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub source_tarball: bool,
}

fn default_checksum_kind() -> ChecksumKind {
    ChecksumKind::Sha512
}

#[derive(Deserialize)]
struct UserFile {
    #[serde(default)]
    source: Vec<Source>,
}

fn github(name: &str, kind: Kind, repo: &str, asset: &str, checksum: Option<&str>) -> Source {
    Source {
        name: name.to_owned(),
        kind,
        forge: Forge::Github,
        repo: repo.to_owned(),
        asset: Glob::new(asset),
        checksum: checksum.map(Glob::new),
        checksum_kind: ChecksumKind::Sha512,
        source_tarball: false,
    }
}

/// The sources Pirita ships with. Patterns checked against real releases on 2026-12-20:
/// the architecture suffix is explicit because GE and CachyOS publish several variants per release.
pub fn defaults() -> Vec<Source> {
    let proton = Kind::Runner(Family::Proton);
    vec![
        github(
            "Proton-CachyOS",
            proton,
            "CachyOS/proton-cachyos",
            "proton-cachyos-*-x86_64.tar.xz",
            Some("proton-cachyos-*-x86_64.sha512sum"),
        ),
        github(
            "GE-Proton",
            proton,
            "GloriousEggroll/proton-ge-custom",
            "GE-Proton*-x86_64.tar.gz",
            Some("GE-Proton*-x86_64.sha512sum"),
        ),
        github("DXVK", Kind::Dxvk, "doitsujin/dxvk", "dxvk-*.tar.gz", None),
        github(
            "VKD3D-Proton",
            Kind::Vkd3d,
            "HansKristian-Work/vkd3d-proton",
            "vkd3d-proton-*.tar.zst",
            None,
        ),
        github(
            "dxvk-nvapi",
            Kind::Nvapi,
            "jp7677/dxvk-nvapi",
            "dxvk-nvapi-*.tar.gz",
            None,
        ),
        github(
            "LatencyFleX",
            Kind::LatencyFlex,
            "ishitatsuyuki/LatencyFleX",
            "latencyflex-*.tar.xz",
            None,
        ),
        Source {
            source_tarball: true,
            ..github(
                "winetricks",
                Kind::Winetricks,
                "Winetricks/winetricks",
                "*",
                None,
            )
        },
    ]
}

/// Adds the user's `[[source]]` entries to `defaults`; one with a name already present replaces it in place.
pub fn merge(defaults: Vec<Source>, user_toml: &str) -> Result<Vec<Source>, CatalogueError> {
    if user_toml.len() > MAX_USER_TOML {
        return Err(CatalogueError::TooLarge {
            what: "catalogue.toml",
            len: user_toml.len(),
            limit: MAX_USER_TOML,
        });
    }
    let user: UserFile = toml::from_str(user_toml)?;
    let mut out = defaults;
    for source in user.source {
        match out.iter_mut().find(|s| s.name == source.name) {
            Some(slot) => *slot = source,
            None => out.push(source),
        }
    }
    Ok(out)
}
