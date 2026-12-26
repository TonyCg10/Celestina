//! Merged search: apps with a catalog card first (one hit per app across
//! origins), then plain packages.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::alpm_read::{PackageDb, PkgInfo, MAX_QUERY_BYTES};
use crate::catalog::{AppEntry, Catalog, Icon};

/// Most hits one search returns.
pub const MAX_HITS: usize = 200;

/// What the search window lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Applications with an AppStream card only.
    Apps,
    /// Applications first, then every matching package.
    All,
}

/// Where a hit can be installed from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// A sync repository: updates with the system.
    Repo {
        repo: String,
    },
    Aur,
    Flathub {
        remote: String,
        installation: String,
        reference: String,
    },
}

impl Origin {
    /// Lower is recommended first: repositories, then Flatpak, then the AUR.
    fn priority(&self) -> u8 {
        match self {
            Self::Repo { .. } => 0,
            Self::Flathub { .. } => 1,
            Self::Aur => 2,
        }
    }
}

/// One row of the result list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    /// App id for a card, package name otherwise.
    pub id: String,
    pub name: String,
    pub summary: String,
    pub icon: Option<Icon>,
    /// An AppStream card exists; false rows open the technical card.
    pub has_card: bool,
    /// The repository package, when a repository origin exists.
    pub package: Option<String>,
    pub installed: bool,
    pub origins: Vec<Origin>,
    /// The origin the selector preselects.
    pub recommended: Origin,
}

impl Hit {
    /// Adds an origin found later (the AUR search) and re-picks the recommended one.
    pub fn add_origin(&mut self, origin: Origin) {
        if !self.origins.contains(&origin) {
            self.origins.push(origin);
            self.origins.sort_by_key(Origin::priority);
            self.recommended = self.origins[0].clone();
        }
    }
}

/// Searches the catalog and the package database.
#[must_use]
pub fn search(catalog: &Catalog, db: &dyn PackageDb, query: &str, scope: Scope) -> Vec<Hit> {
    let q = clip(query.trim()).to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut apps: Vec<Hit> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    for (entry, _) in catalog.index().find(&q) {
        if apps.len() >= MAX_HITS {
            break;
        }
        if let Some(hit) = app_hit(entry, db) {
            seen_keys.insert(entry.key.clone());
            apps.push(hit);
        }
    }
    if scope == Scope::Apps {
        return apps;
    }

    let mut packages: Vec<(u8, Hit)> = Vec::new();
    let in_apps: HashSet<String> = apps.iter().filter_map(|h| h.package.clone()).collect();
    for p in db.search(&q) {
        if in_apps.contains(&p.name) {
            continue;
        }
        if let Some(entry) = catalog.index().by_package(&p.name) {
            if seen_keys.insert(entry.key.clone()) {
                if let Some(hit) = app_hit(entry, db) {
                    apps.push(hit);
                    continue;
                }
            } else {
                continue;
            }
        }
        packages.push((package_rank(&p.name, &q), package_hit(p)));
    }
    packages.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    apps.truncate(MAX_HITS);
    apps.extend(packages.into_iter().map(|(_, h)| h).take(MAX_HITS));
    apps
}

fn clip(q: &str) -> &str {
    let mut end = q.len().min(MAX_QUERY_BYTES);
    while !q.is_char_boundary(end) {
        end -= 1;
    }
    &q[..end]
}

fn package_rank(name: &str, q: &str) -> u8 {
    let n = name.to_lowercase();
    if n == q {
        0
    } else if n.starts_with(q) {
        1
    } else if n.contains(q) {
        2
    } else {
        3
    }
}

pub fn app_hit(entry: &AppEntry, db: &dyn PackageDb) -> Option<Hit> {
    let mut origins = Vec::new();
    let mut package = None;
    let mut installed = false;
    for name in &entry.packages {
        let Some(info) = db.info(name) else { continue };
        let Some(repo) = info.repo else { continue };
        origins.push(Origin::Repo { repo });
        installed |= info.installed;
        package.get_or_insert_with(|| name.clone());
    }
    for f in &entry.flatpaks {
        origins.push(Origin::Flathub {
            remote: f.remote.clone(),
            installation: f.installation.clone(),
            reference: f.reference.clone(),
        });
    }
    origins.sort_by_key(Origin::priority);
    origins.dedup();
    let recommended = origins.first()?.clone();
    Some(Hit {
        id: entry.id.clone(),
        name: entry.name.clone(),
        summary: entry.summary.clone(),
        icon: entry.icon.clone(),
        has_card: true,
        package,
        installed,
        origins,
        recommended,
    })
}

fn package_hit(p: PkgInfo) -> Hit {
    let origin = Origin::Repo {
        repo: p.repo.clone().unwrap_or_default(),
    };
    Hit {
        id: p.name.clone(),
        name: p.name.clone(),
        summary: p.description,
        icon: None,
        has_card: false,
        package: Some(p.name),
        installed: p.installed,
        origins: vec![origin.clone()],
        recommended: origin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alpm_read::fake::FakeDb;
    use crate::catalog::test_support::*;
    use crate::catalog::CatalogSources;

    fn catalog_with(t: &TempDir, repo: &str, flathub: &str) -> Catalog {
        let src: CatalogSources = write_sources(&t.0, repo, flathub);
        Catalog::load(&src, &t.0.join("cache"))
    }

    #[test]
    fn firefox_is_one_hit_with_two_origins_repos_recommended() {
        let t = TempDir::new();
        let cat = catalog_with(&t, REPO_FIREFOX, FLATHUB_FIREFOX);
        let db = FakeDb::with(&[
            (
                "firefox",
                "cachyos-extra-znver4",
                "Fast, Private & Safe Web Browser",
                true,
            ),
            (
                "firefox-i18n-es",
                "extra",
                "Spanish language pack for Firefox",
                false,
            ),
        ]);
        let hits = search(&cat, &db, "firefox", Scope::Apps);
        assert_eq!(hits.len(), 1);
        let h = &hits[0];
        assert_eq!(h.name, "Firefox");
        assert_eq!(h.origins.len(), 2);
        assert_eq!(
            h.recommended,
            Origin::Repo {
                repo: "cachyos-extra-znver4".into()
            }
        );
        assert_eq!(
            h.origins[1],
            Origin::Flathub {
                remote: "flathub".into(),
                installation: "user".into(),
                reference: "app/org.mozilla.firefox/x86_64/stable".into(),
            }
        );
        assert!(h.installed);
        assert_eq!(h.package.as_deref(), Some("firefox"));

        let all = search(&cat, &db, "firefox", Scope::All);
        assert_eq!(all.len(), 2, "the firefox package is not listed twice");
        assert!(all[0].has_card && !all[1].has_card);
        assert_eq!(all[1].name, "firefox-i18n-es");
    }

    #[test]
    fn apps_before_packages() {
        let t = TempDir::new();
        let extra =
            "<component type=\"desktop-application\"><id>org.x.Zed</id><name>Zed Editor</name>\
            <summary>An editor</summary><pkgname>zed</pkgname></component>";
        let cat = catalog_with(&t, extra, "");
        let db = FakeDb::with(&[
            ("a-editor-lib", "extra", "editor library", false),
            ("editor", "extra", "plain editor", false),
            ("zed", "extra", "An editor", false),
        ]);
        let hits = search(&cat, &db, "editor", Scope::All);
        let names: Vec<_> = hits.iter().map(|h| (h.name.as_str(), h.has_card)).collect();
        assert_eq!(
            names,
            [
                ("Zed Editor", true),
                ("editor", false),
                ("a-editor-lib", false)
            ],
            "card first; exact name before contains"
        );
        assert_eq!(search(&cat, &db, "editor", Scope::Apps).len(), 1);
    }

    #[test]
    fn app_whose_package_left_the_repos_has_no_repo_origin() {
        let t = TempDir::new();
        let cat = catalog_with(&t, REPO_FIREFOX, FLATHUB_FIREFOX);
        let db = FakeDb::default();
        let hits = search(&cat, &db, "firefox", Scope::Apps);
        assert_eq!(hits.len(), 1);
        assert!(matches!(hits[0].recommended, Origin::Flathub { .. }));
        assert_eq!(hits[0].package, None);
    }

    #[test]
    fn package_with_a_card_found_by_description_is_an_app_row() {
        let t = TempDir::new();
        let cat = catalog_with(&t, REPO_FIREFOX, "");
        let db = FakeDb::with(&[(
            "firefox",
            "extra",
            "Standalone web browser from mozilla.org",
            false,
        )]);
        let hits = search(&cat, &db, "standalone", Scope::All);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].has_card);
    }

    #[test]
    fn empty_and_huge_queries_are_safe() {
        let t = TempDir::new();
        let cat = catalog_with(&t, REPO_FIREFOX, "");
        let db = FakeDb::default();
        assert!(search(&cat, &db, "   ", Scope::All).is_empty());
        let huge = "\u{e9}".repeat(100_000);
        let _ = search(&cat, &db, &huge, Scope::All);
    }

    #[test]
    fn add_origin_repicks_recommended() {
        let mut h = package_hit(PkgInfo {
            name: "x".into(),
            repo: Some("extra".into()),
            ..PkgInfo::default()
        });
        h.add_origin(Origin::Aur);
        assert_eq!(h.origins.len(), 2);
        assert_eq!(
            h.recommended,
            Origin::Repo {
                repo: "extra".into()
            }
        );
        h.add_origin(Origin::Aur);
        assert_eq!(h.origins.len(), 2);
    }
}
