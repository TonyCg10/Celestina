//! Berilo packages (threat model 6.2): the manifest, the site patterns a
//! package runs on, the file checks of a package folder, pinned hashes,
//! what an update must ask again, and the per-site storage the bridge
//! offers.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

pub const MAX_MANIFEST: u64 = 64 * 1024;
pub const MAX_PACKAGE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_FILES: usize = 256;
/// Hosts a package from a file, a link or a development folder may list (D6).
pub const MAX_USER_HOSTS: usize = 50;
/// What a package may store per site.
pub const MAX_STORAGE_PER_SITE: usize = 1024 * 1024;
pub const MANIFEST: &str = "manifest.toml";

/// Sites no package ever runs on: the vault's own.
pub const VAULT_SITES: &[&str] = &["bitwarden.com", "bitwarden.eu"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    /// Bridge storage, per package and per site.
    Storage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunAt {
    DocumentStart,
    #[default]
    DocumentEnd,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub sites: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub scripts: Vec<String>,
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default, rename = "run-at")]
    pub run_at: RunAt,
}

/// Where a package comes from; house packages may run on every site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    House,
    User,
    Development,
}

/// A site a package runs on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SitePattern {
    /// Every page (house packages only).
    All,
    /// One host exactly; `http` only for `localhost`.
    Host { https: bool, host: String },
    /// A registrable site and its subdomains (`https://*.site/*`).
    Subdomains(String),
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PackageError {
    #[error("the manifest is larger than {MAX_MANIFEST} bytes")]
    ManifestTooLarge,
    #[error("the manifest is not valid: {0}")]
    Manifest(String),
    #[error("the package id must be 1 to 64 of a-z, 0-9, '-' and '.'")]
    BadId,
    #[error("site pattern not allowed: {0}")]
    BadSite(String),
    #[error("only house packages may run on every site")]
    AllSites,
    #[error("more than {MAX_USER_HOSTS} sites")]
    TooManySites,
    #[error("file path not allowed: {0}")]
    BadPath(String),
    #[error("not a regular file: {0}")]
    NotRegular(String),
    #[error("the package is larger than allowed")]
    TooLarge,
    #[error("the style {0} loads outside content (url, image-set or @import)")]
    UnsafeStyle(String),
    #[error("the package lists nothing to run")]
    Empty,
    #[error("io: {0}")]
    Io(String),
    #[error("a file changed since install: {0}")]
    Tampered(String),
}

fn io(e: std::io::Error) -> PackageError {
    PackageError::Io(e.to_string())
}

/// Parses one site pattern of a manifest.
pub fn parse_site(pattern: &str) -> Result<SitePattern, PackageError> {
    let bad = || PackageError::BadSite(pattern.to_owned());
    if pattern == "*://*/*" || pattern == "<all_urls>" {
        return Ok(SitePattern::All);
    }
    let (https, rest) = if let Some(rest) = pattern.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = pattern.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(bad());
    };
    let host = rest.strip_suffix("/*").ok_or_else(bad)?;
    if host.is_empty() || host.contains(['/', ':', '@', '?', '#']) {
        return Err(bad());
    }
    if let Some(site) = host.strip_prefix("*.") {
        if !https
            || site.contains('*')
            || !site.contains('.')
            || crate::site::is_public_suffix(site)
        {
            return Err(bad());
        }
        return Ok(SitePattern::Subdomains(site.to_ascii_lowercase()));
    }
    if host.contains('*') || (!https && host != "localhost") {
        return Err(bad());
    }
    Ok(SitePattern::Host {
        https,
        host: host.to_ascii_lowercase(),
    })
}

impl SitePattern {
    pub fn matches(&self, url: &Url) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        match self {
            Self::All => matches!(url.scheme(), "http" | "https"),
            Self::Host { https, host: h } => {
                url.scheme() == if *https { "https" } else { "http" } && host == h
            }
            Self::Subdomains(site) => {
                url.scheme() == "https" && (host == site || host.ends_with(&format!(".{site}")))
            }
        }
    }
}

fn is_vault_site(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    VAULT_SITES
        .iter()
        .any(|v| host == *v || host.ends_with(&format!(".{v}")))
}

/// A checked package: its manifest and parsed sites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub manifest: Manifest,
    pub sites: Vec<SitePattern>,
    pub origin: Origin,
}

impl Package {
    /// Parses and checks a manifest's text.
    pub fn from_manifest(text: &str, origin: Origin) -> Result<Self, PackageError> {
        if text.len() as u64 > MAX_MANIFEST {
            return Err(PackageError::ManifestTooLarge);
        }
        let manifest: Manifest =
            toml::from_str(text).map_err(|e| PackageError::Manifest(e.to_string()))?;
        let id_ok = !manifest.id.is_empty()
            && manifest.id.len() <= 64
            && manifest
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
            && !manifest.id.starts_with('.');
        if !id_ok {
            return Err(PackageError::BadId);
        }
        if manifest.scripts.is_empty() && manifest.styles.is_empty() {
            return Err(PackageError::Empty);
        }
        for path in manifest.scripts.iter().chain(&manifest.styles) {
            check_relative(path)?;
        }
        let sites = manifest
            .sites
            .iter()
            .map(|s| parse_site(s))
            .collect::<Result<Vec<_>, _>>()?;
        if origin != Origin::House {
            if sites.contains(&SitePattern::All) {
                return Err(PackageError::AllSites);
            }
            if sites.len() > MAX_USER_HOSTS {
                return Err(PackageError::TooManySites);
            }
        }
        Ok(Self {
            manifest,
            sites,
            origin,
        })
    }

    /// Styles only: the lower class on the permission sheet.
    pub fn styles_only(&self) -> bool {
        self.manifest.scripts.is_empty()
    }

    /// Whether the package runs on the page at `url`.
    pub fn runs_on(&self, url: &Url) -> bool {
        if url.scheme() == "file" || is_vault_site(url) {
            return false;
        }
        self.sites.iter().any(|s| s.matches(url))
    }

    /// Hosts and permissions for the permission sheet and the update check.
    pub fn grants(&self) -> (BTreeSet<SitePattern>, BTreeSet<String>) {
        let perms = self
            .manifest
            .permissions
            .iter()
            .map(|p| format!("{p:?}"))
            .collect();
        (self.sites.iter().cloned().collect(), perms)
    }
}

/// A manifest path: relative, no `..`, no root, no empty part.
pub fn check_relative(path: &str) -> Result<(), PackageError> {
    let bad = || PackageError::BadPath(path.to_owned());
    if path.is_empty() || path.contains('\\') {
        return Err(bad());
    }
    let p = Path::new(path);
    if p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(bad());
    }
    Ok(())
}

/// What a new version adds that the person must approve (6.2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Additions {
    pub sites: Vec<SitePattern>,
    pub permissions: Vec<String>,
    /// Scripts added to a package that had only styles.
    pub scripts: bool,
}

impl Additions {
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty() && self.permissions.is_empty() && !self.scripts
    }
}

/// What `new` asks beyond `old`; an empty result installs without asking.
pub fn update_additions(old: &Package, new: &Package) -> Additions {
    let (old_sites, old_perms) = old.grants();
    let (new_sites, new_perms) = new.grants();
    Additions {
        sites: new_sites.difference(&old_sites).cloned().collect(),
        permissions: new_perms.difference(&old_perms).cloned().collect(),
        scripts: old.styles_only() && !new.styles_only(),
    }
}

/// Reads and checks a package folder: the manifest, every listed file
/// regular (no links), the size caps, styles without outside loads.
/// Returns the package and the SHA-256 of the manifest and each listed file.
pub fn check_folder(
    dir: &Path,
    origin: Origin,
) -> Result<(Package, BTreeMap<String, String>), PackageError> {
    let manifest_path = dir.join(MANIFEST);
    let meta = std::fs::symlink_metadata(&manifest_path).map_err(io)?;
    if !meta.file_type().is_file() {
        return Err(PackageError::NotRegular(MANIFEST.to_owned()));
    }
    if meta.len() > MAX_MANIFEST {
        return Err(PackageError::ManifestTooLarge);
    }
    let manifest_bytes = read_regular(dir, MANIFEST)?;
    let text = String::from_utf8(manifest_bytes.clone())
        .map_err(|e| PackageError::Manifest(e.to_string()))?;
    let package = Package::from_manifest(&text, origin)?;
    let files: Vec<&String> = package
        .manifest
        .scripts
        .iter()
        .chain(&package.manifest.styles)
        .collect();
    if files.len() > MAX_FILES {
        return Err(PackageError::TooLarge);
    }
    let mut total = meta.len();
    let mut hashes = BTreeMap::new();
    hashes.insert(MANIFEST.to_owned(), hex(&Sha256::digest(&manifest_bytes)));
    for name in files {
        let bytes = read_regular(dir, name)?;
        total += bytes.len() as u64;
        if total > MAX_PACKAGE_BYTES {
            return Err(PackageError::TooLarge);
        }
        if package.manifest.styles.contains(name) && unsafe_style(&bytes) {
            return Err(PackageError::UnsafeStyle(name.clone()));
        }
        hashes.insert(name.clone(), hex(&Sha256::digest(&bytes)));
    }
    Ok((package, hashes))
}

/// A checked package with its files as read: the bytes handed back are the
/// bytes hashed, so nothing changes between the check and the use. `pinned`
/// (the install's hashes; `None` for house and development packages) must
/// match every file.
pub fn load_folder(
    dir: &Path,
    origin: Origin,
    pinned: Option<&BTreeMap<String, String>>,
) -> Result<(Package, BTreeMap<String, Vec<u8>>), PackageError> {
    let (package, manifest_hashes) = check_folder(dir, origin)?;
    if let Some(pinned) = pinned {
        if pinned.get(MANIFEST) != manifest_hashes.get(MANIFEST) {
            return Err(PackageError::Tampered(MANIFEST.to_owned()));
        }
    }
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    for name in package
        .manifest
        .scripts
        .iter()
        .chain(&package.manifest.styles)
    {
        let bytes = read_regular(dir, name)?;
        total += bytes.len() as u64;
        if total > MAX_PACKAGE_BYTES {
            return Err(PackageError::TooLarge);
        }
        if package.manifest.styles.contains(name) && unsafe_style(&bytes) {
            return Err(PackageError::UnsafeStyle(name.clone()));
        }
        if let Some(pinned) = pinned {
            if pinned.get(name) != Some(&hex(&Sha256::digest(&bytes))) {
                return Err(PackageError::Tampered(name.clone()));
            }
        }
        files.insert(name.clone(), bytes);
    }
    if let Some(pinned) = pinned {
        if pinned
            .keys()
            .any(|name| name != MANIFEST && !files.contains_key(name))
        {
            return Err(PackageError::Tampered(MANIFEST.to_owned()));
        }
    }
    Ok((package, files))
}

/// Unpacks a package archive (zip) the person picked into `dest`, which
/// must not exist: at most [`MAX_PACKAGE_BYTES`] packed and unpacked,
/// [`MAX_FILES`] entries, regular files and folders only, every path
/// relative without `..`. Files are written 0600, folders 0700.
pub fn unpack(archive: &[u8], dest: &Path) -> Result<(), PackageError> {
    use std::{
        fs::{DirBuilder, OpenOptions},
        io::{Read, Write},
        os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    };
    if archive.len() as u64 > MAX_PACKAGE_BYTES {
        return Err(PackageError::TooLarge);
    }
    let bad = |e: zip::result::ZipError| PackageError::Io(e.to_string());
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).map_err(bad)?;
    if zip.len() > MAX_FILES + 1 {
        return Err(PackageError::TooLarge);
    }
    DirBuilder::new().mode(0o700).create(dest).map_err(io)?;
    let mut total = 0u64;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(bad)?;
        let name = entry.name().trim_end_matches('/').to_owned();
        check_relative(&name)?;
        // Unix mode: only plain files and folders (no links, devices, fifos).
        let kind = entry.unix_mode().map(|mode| mode & 0o170_000);
        let path = dest.join(&name);
        if entry.is_dir() {
            if kind.is_some_and(|k| k != 0o040_000) {
                return Err(PackageError::NotRegular(name));
            }
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&path)
                .map_err(io)?;
            continue;
        }
        if kind.is_some_and(|k| k != 0o100_000) {
            return Err(PackageError::NotRegular(name));
        }
        if let Some(parent) = path.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(io)?;
        }
        let mut bytes = Vec::new();
        let room = MAX_PACKAGE_BYTES - total;
        (&mut entry)
            .take(room + 1)
            .read_to_end(&mut bytes)
            .map_err(io)?;
        total += bytes.len() as u64;
        if total > MAX_PACKAGE_BYTES {
            return Err(PackageError::TooLarge);
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(io)?;
        file.write_all(&bytes).map_err(io)?;
    }
    Ok(())
}

/// A listed file's bytes; every component must be a real directory or a
/// regular file, never a link.
fn read_regular(dir: &Path, name: &str) -> Result<Vec<u8>, PackageError> {
    check_relative(name)?;
    let mut path = PathBuf::from(dir);
    for part in Path::new(name).components() {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).map_err(io)?;
        if meta.file_type().is_symlink() {
            return Err(PackageError::NotRegular(name.to_owned()));
        }
    }
    let meta = std::fs::symlink_metadata(&path).map_err(io)?;
    if !meta.file_type().is_file() {
        return Err(PackageError::NotRegular(name.to_owned()));
    }
    if meta.len() > MAX_PACKAGE_BYTES {
        return Err(PackageError::TooLarge);
    }
    std::fs::read(&path).map_err(io)
}

fn unsafe_style(css: &[u8]) -> bool {
    if css.contains(&b'\\') {
        return true;
    }
    let lower = String::from_utf8_lossy(css).to_ascii_lowercase();
    ["url(", "image-set(", "@import"]
        .iter()
        .any(|bad| lower.contains(bad))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// At load: every file still matches the hashes pinned at install
/// (development packages are not pinned).
pub fn verify_pinned(dir: &Path, pinned: &BTreeMap<String, String>) -> Result<(), PackageError> {
    for (name, hash) in pinned {
        let bytes = read_regular(dir, name)?;
        if hex(&Sha256::digest(&bytes)) != *hash {
            return Err(PackageError::Tampered(name.clone()));
        }
    }
    Ok(())
}

/// One package's bridge storage: per site, capped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Storage {
    sites: BTreeMap<String, BTreeMap<String, String>>,
}

impl Storage {
    fn used(values: &BTreeMap<String, String>) -> usize {
        values.iter().map(|(k, v)| k.len() + v.len()).sum()
    }

    /// The value the package stored for `site`; another site's is never seen.
    pub fn get(&self, site: &str, key: &str) -> Option<&str> {
        self.sites.get(site)?.get(key).map(String::as_str)
    }

    /// Stores a value; refused past `MAX_STORAGE_PER_SITE` for the site.
    pub fn set(&mut self, site: &str, key: &str, value: &str) -> bool {
        let values = self.sites.entry(site.to_owned()).or_default();
        let old = values.get(key).map_or(0, |v| key.len() + v.len());
        if Self::used(values) - old + key.len() + value.len() > MAX_STORAGE_PER_SITE {
            return false;
        }
        values.insert(key.to_owned(), value.to_owned());
        true
    }

    pub fn remove(&mut self, site: &str, key: &str) {
        if let Some(values) = self.sites.get_mut(site) {
            values.remove(key);
        }
    }
}

#[cfg(test)]
mod tests;
