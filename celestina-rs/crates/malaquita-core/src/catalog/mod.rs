//! App catalog: AppStream from the repositories and Flatpak remotes, merged
//! into one index and cached by source mtimes.

pub mod appstream;
pub mod index;

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

pub use appstream::{AppStreamError, Component, Icon};
pub use index::{AppEntry, FlatpakRef, Index};

use appstream::IconBase;
use index::Source;

/// The cache file name under the cache directory.
pub const CACHE_FILE: &str = "catalog-v1.json";
const MAX_CACHE_BYTES: u64 = 128 * 1024 * 1024;
const CACHE_FORMAT: u32 = 1;

/// One Flatpak remote's catalog file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakSource {
    /// `"user"` or `"system"`.
    pub installation: String,
    pub remote: String,
    /// `…/appstream/<remote>/<arch>/active/appstream.xml.gz`.
    pub path: PathBuf,
}

/// Catalog files to read; a list so tests use temporary paths.
#[derive(Debug, Clone, Default)]
pub struct CatalogSources {
    /// Repository `*.xml.gz` files (their icons sit in `../icons/<origin>/`).
    pub repos: Vec<PathBuf>,
    pub flatpak: Vec<FlatpakSource>,
}

impl CatalogSources {
    /// The files of this machine: swcatalog plus the user and system Flatpak
    /// installations.
    #[must_use]
    pub fn system() -> Self {
        let mut flatpak_roots = Vec::new();
        if let Some(data) = celestina_core::xdg::data_home() {
            flatpak_roots.push(("user".to_owned(), data.join("flatpak/appstream")));
        }
        flatpak_roots.push((
            "system".to_owned(),
            PathBuf::from("/var/lib/flatpak/appstream"),
        ));
        Self::discover(Path::new("/usr/share/swcatalog"), &flatpak_roots)
    }

    /// Lists `<swcatalog>/xml/*.xml.gz` and `<root>/<remote>/<arch>/active/appstream.xml.gz`.
    #[must_use]
    pub fn discover(swcatalog: &Path, flatpak_roots: &[(String, PathBuf)]) -> Self {
        let mut repos = sorted_entries(&swcatalog.join("xml"))
            .into_iter()
            .filter(|p| p.to_string_lossy().ends_with(".xml.gz"))
            .collect::<Vec<_>>();
        repos.sort();
        let mut flatpak = Vec::new();
        for (installation, root) in flatpak_roots {
            for remote_dir in sorted_entries(root) {
                let Some(remote) = remote_dir.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let path = remote_dir
                    .join(std::env::consts::ARCH)
                    .join("active/appstream.xml.gz");
                if path.is_file() {
                    flatpak.push(FlatpakSource {
                        installation: installation.clone(),
                        remote: remote.to_owned(),
                        path,
                    });
                }
            }
        }
        Self { repos, flatpak }
    }
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    v.sort();
    v
}

/// A source file as the cache saw it; equal stamps mean "do not reparse".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    path: String,
    mtime_secs: u64,
    mtime_nanos: u32,
    len: u64,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let md = std::fs::metadata(path).ok()?;
    if !md.is_file() {
        return None;
    }
    let d = md.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Stamp {
        path: path.to_string_lossy().into_owned(),
        mtime_secs: d.as_secs(),
        mtime_nanos: d.subsec_nanos(),
        len: md.len(),
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedSource {
    stamp: Stamp,
    components: Vec<Component>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheDoc {
    format: u32,
    sources: Vec<CachedSource>,
}

/// A catalog file that could not be read; the rest of the catalog still loads.
#[derive(Debug)]
pub struct SourceError {
    pub path: PathBuf,
    pub error: AppStreamError,
}

/// The loaded catalog: every application the sources describe.
#[derive(Debug, Default)]
pub struct Catalog {
    index: Index,
    from_cache: bool,
    errors: Vec<SourceError>,
}

impl Catalog {
    /// Reads every source, reusing the cache for files whose mtime and size are unchanged.
    #[must_use]
    pub fn load(sources: &CatalogSources, cache: &Path) -> Self {
        let cache_path = cache.join(CACHE_FILE);
        let cached = read_cache(&cache_path);
        let mut reused_all = true;
        let mut fresh = CacheDoc {
            format: CACHE_FORMAT,
            sources: Vec::new(),
        };
        let mut errors = Vec::new();
        let mut parts: Vec<(Source, Vec<Component>)> = Vec::new();

        let mut one = |path: &Path, icons: IconBase, source: Source| {
            let Some(st) = stamp(path) else { return };
            let hit = cached
                .as_ref()
                .and_then(|c| c.sources.iter().find(|s| s.stamp == st));
            let components = if let Some(h) = hit {
                h.components.clone()
            } else {
                reused_all = false;
                match appstream::parse_gz_file(path, &icons) {
                    Ok(c) => c,
                    Err(error) => {
                        errors.push(SourceError {
                            path: path.to_path_buf(),
                            error,
                        });
                        return;
                    }
                }
            };
            fresh.sources.push(CachedSource {
                stamp: st,
                components: components.clone(),
            });
            parts.push((source, components));
        };

        for repo in &sources.repos {
            let icons = IconBase {
                dir: repo
                    .parent()
                    .and_then(Path::parent)
                    .map_or_else(PathBuf::new, |p| p.join("icons")),
                per_origin: true,
            };
            one(repo, icons, Source::Repo);
        }
        for f in &sources.flatpak {
            let icons = IconBase {
                dir: f
                    .path
                    .parent()
                    .map_or_else(PathBuf::new, |p| p.join("icons")),
                per_origin: false,
            };
            one(
                &f.path,
                icons,
                Source::Flatpak {
                    remote: f.remote.clone(),
                    installation: f.installation.clone(),
                },
            );
        }

        let unchanged = reused_all
            && errors.is_empty()
            && cached
                .as_ref()
                .is_some_and(|c| c.sources.len() == fresh.sources.len());
        if !unchanged && errors.is_empty() {
            write_cache(cache, &cache_path, &fresh);
        }
        Self {
            index: Index::build(parts),
            from_cache: unchanged,
            errors,
        }
    }

    /// A catalog from components already in hand.
    #[must_use]
    pub fn from_parts(parts: Vec<(Source, Vec<Component>)>) -> Self {
        Self {
            index: Index::build(parts),
            from_cache: false,
            errors: Vec::new(),
        }
    }

    #[must_use]
    pub fn index(&self) -> &Index {
        &self.index
    }

    #[must_use]
    pub fn apps(&self) -> &[AppEntry] {
        self.index.apps()
    }

    /// Whether the last [`Catalog::load`] parsed nothing.
    #[must_use]
    pub fn loaded_from_cache(&self) -> bool {
        self.from_cache
    }

    #[must_use]
    pub fn errors(&self) -> &[SourceError] {
        &self.errors
    }
}

fn read_cache(path: &Path) -> Option<CacheDoc> {
    let bytes = celestina_core::atomic_file::read_bounded(path, MAX_CACHE_BYTES).ok()??;
    let doc: CacheDoc = serde_json::from_slice(&bytes).ok()?;
    (doc.format == CACHE_FORMAT).then_some(doc)
}

/// Best effort: a catalog that cannot be cached is still a catalog.
fn write_cache(dir: &Path, path: &Path, doc: &CacheDoc) {
    if celestina_core::xdg::ensure_private_dir(dir).is_err() {
        return;
    }
    if let Ok(bytes) = serde_json::to_vec(doc) {
        let _ = celestina_core::atomic_file::replace_private(path, &bytes);
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static N: AtomicU32 = AtomicU32::new(0);

    /// A private temp directory, removed on drop.
    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "malaquita-core-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn gz(xml: &str) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(xml.as_bytes()).unwrap();
        e.finish().unwrap()
    }

    pub const REPO_FIREFOX: &str = include_str!("../../tests/fixtures/repo-firefox.xml");
    pub const FLATHUB_FIREFOX: &str = include_str!("../../tests/fixtures/flathub-firefox.xml");

    /// Writes `<root>/share/xml/extra.xml.gz` and a user Flatpak remote catalog.
    pub fn write_sources(
        root: &std::path::Path,
        repo_body: &str,
        flathub_body: &str,
    ) -> super::CatalogSources {
        let repo = root.join("share/xml/extra.xml.gz");
        std::fs::create_dir_all(repo.parent().unwrap()).unwrap();
        std::fs::write(
            &repo,
            gz(&format!("<?xml version=\"1.0\"?><components version=\"1.0\" origin=\"archlinux-arch-extra\">{repo_body}</components>")),
        )
        .unwrap();
        let fp = root
            .join("fp/flathub")
            .join(std::env::consts::ARCH)
            .join("active/appstream.xml.gz");
        std::fs::create_dir_all(fp.parent().unwrap()).unwrap();
        std::fs::write(
            &fp,
            gz(&format!("<?xml version=\"1.0\"?><components version=\"0.8\" origin=\"flatpak\">{flathub_body}</components>")),
        )
        .unwrap();
        super::CatalogSources {
            repos: vec![repo],
            flatpak: vec![super::FlatpakSource {
                installation: "user".into(),
                remote: "flathub".into(),
                path: fp,
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn cache_reused_when_mtimes_same() {
        let t = TempDir::new();
        let src = write_sources(&t.0, REPO_FIREFOX, FLATHUB_FIREFOX);
        let cache = t.0.join("cache");

        let first = Catalog::load(&src, &cache);
        assert!(!first.loaded_from_cache());
        assert_eq!(first.apps().len(), 1);

        // Replace the file with garbage but keep its size and mtime: a reparse would fail.
        let repo = &src.repos[0];
        let st = std::fs::metadata(repo).unwrap();
        let mtime = st.modified().unwrap();
        let junk = vec![b'x'; usize::try_from(st.len()).unwrap()];
        std::fs::write(repo, junk).unwrap();
        std::fs::File::options()
            .write(true)
            .open(repo)
            .unwrap()
            .set_modified(mtime)
            .unwrap();

        let second = Catalog::load(&src, &cache);
        assert!(second.loaded_from_cache());
        assert!(second.errors().is_empty());
        assert_eq!(second.apps().len(), 1);
        assert_eq!(second.apps()[0].packages, ["firefox"]);
    }

    #[test]
    fn changed_mtime_reparses_only_that_source() {
        let t = TempDir::new();
        let src = write_sources(&t.0, REPO_FIREFOX, FLATHUB_FIREFOX);
        let cache = t.0.join("cache");
        let _ = Catalog::load(&src, &cache);

        let repo = &src.repos[0];
        let mtime = std::fs::metadata(repo).unwrap().modified().unwrap();
        std::fs::File::options()
            .write(true)
            .open(repo)
            .unwrap()
            .set_modified(mtime + std::time::Duration::from_secs(5))
            .unwrap();
        let again = Catalog::load(&src, &cache);
        assert!(!again.loaded_from_cache());
        assert_eq!(again.apps().len(), 1);
    }

    #[test]
    fn broken_source_is_reported_and_others_load() {
        let t = TempDir::new();
        let src = write_sources(&t.0, REPO_FIREFOX, FLATHUB_FIREFOX);
        std::fs::write(&src.repos[0], b"not gzip at all").unwrap();
        let c = Catalog::load(&src, &t.0.join("cache"));
        assert_eq!(c.errors().len(), 1);
        assert_eq!(c.apps().len(), 1);
        assert!(c.apps()[0].packages.is_empty());
        assert_eq!(c.apps()[0].flatpaks.len(), 1);
    }

    #[test]
    fn gzip_bomb_is_refused_not_expanded() {
        let t = TempDir::new();
        let src = write_sources(&t.0, REPO_FIREFOX, FLATHUB_FIREFOX);
        // Valid XML head, then enough zeros to pass the decompressed bound.
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut e, b"<components><!--").unwrap();
        let block = vec![b'a'; 1024 * 1024];
        for _ in 0..=(appstream::MAX_XML_BYTES / (1024 * 1024)) {
            std::io::Write::write_all(&mut e, &block).unwrap();
        }
        let bytes = e.finish().unwrap();
        assert!(bytes.len() < 4 * 1024 * 1024, "the bomb is small on disk");
        std::fs::write(&src.repos[0], bytes).unwrap();
        let c = Catalog::load(&src, &t.0.join("cache"));
        assert!(matches!(c.errors()[0].error, AppStreamError::TooLarge));
    }

    #[test]
    fn discover_lists_swcatalog_and_remotes() {
        let t = TempDir::new();
        let src = write_sources(&t.0, "", "");
        let found =
            CatalogSources::discover(&t.0.join("share"), &[("user".into(), t.0.join("fp"))]);
        assert_eq!(found.repos, src.repos);
        assert_eq!(found.flatpak, src.flatpak);
    }
}
