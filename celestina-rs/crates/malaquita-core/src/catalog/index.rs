//! Merged app index: one entry per application across repos and Flatpak
//! remotes, with the name/keyword match rank search orders by.

use std::collections::HashMap;

use super::appstream::{Component, Icon};

/// A Flatpak ref an application can be installed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakRef {
    pub reference: String,
    pub remote: String,
    /// `"user"` or `"system"`.
    pub installation: String,
}

/// An application with everything the catalog knows about it.
#[derive(Debug, Clone)]
pub struct AppEntry {
    /// Lower-cased id without `.desktop`; the merge key across origins.
    pub key: String,
    pub id: String,
    pub name: String,
    pub summary: String,
    pub keywords: Vec<String>,
    pub categories: Vec<String>,
    pub icon: Option<Icon>,
    /// Repository packages that ship it, in catalog order.
    pub packages: Vec<String>,
    pub flatpaks: Vec<FlatpakRef>,
    name_lc: String,
    haystack_lc: String,
}

/// Where a parsed component came from.
#[derive(Debug, Clone)]
pub enum Source {
    Repo,
    Flatpak {
        remote: String,
        installation: String,
    },
}

/// The merge key: ids differ only by case and a `.desktop` suffix.
#[must_use]
pub fn app_key(id: &str) -> String {
    let lc = id.to_lowercase();
    lc.strip_suffix(".desktop").map(str::to_owned).unwrap_or(lc)
}

/// All applications, merged by [`app_key`].
#[derive(Debug, Default)]
pub struct Index {
    apps: Vec<AppEntry>,
    by_package: HashMap<String, usize>,
}

impl Index {
    /// Merges components of several sources; the first source with a field wins it.
    #[must_use]
    pub fn build(sources: Vec<(Source, Vec<Component>)>) -> Self {
        let mut apps: Vec<AppEntry> = Vec::new();
        let mut by_key: HashMap<String, usize> = HashMap::new();
        for (source, components) in sources {
            for c in components {
                let key = app_key(&c.id);
                let idx = *by_key.entry(key.clone()).or_insert_with(|| {
                    apps.push(AppEntry {
                        key,
                        id: c.id.clone(),
                        name: c.name.clone(),
                        summary: c.summary.clone(),
                        keywords: Vec::new(),
                        categories: Vec::new(),
                        icon: None,
                        packages: Vec::new(),
                        flatpaks: Vec::new(),
                        name_lc: String::new(),
                        haystack_lc: String::new(),
                    });
                    apps.len() - 1
                });
                let e = &mut apps[idx];
                if e.summary.is_empty() {
                    e.summary = c.summary;
                }
                for k in c.keywords {
                    if !e.keywords.contains(&k) {
                        e.keywords.push(k);
                    }
                }
                for k in c.categories {
                    if !e.categories.contains(&k) {
                        e.categories.push(k);
                    }
                }
                // A stock name may be in no theme: a picture on disk wins.
                let better = matches!(
                    (&e.icon, &c.icon),
                    (Some(Icon::Stock(_)), Some(Icon::File(_)))
                );
                if e.icon.is_none() || better {
                    e.icon = c.icon;
                }
                match &source {
                    Source::Repo => {
                        if let Some(p) = c.package {
                            if !e.packages.contains(&p) {
                                e.packages.push(p);
                            }
                        }
                    }
                    Source::Flatpak {
                        remote,
                        installation,
                    } => {
                        if let Some(reference) = c.flatpak_ref {
                            let r = FlatpakRef {
                                reference,
                                remote: remote.clone(),
                                installation: installation.clone(),
                            };
                            if !e.flatpaks.contains(&r) {
                                e.flatpaks.push(r);
                            }
                        }
                    }
                }
            }
        }
        apps.retain(|e| !e.packages.is_empty() || !e.flatpaks.is_empty());
        let mut by_package = HashMap::new();
        for (i, e) in apps.iter_mut().enumerate() {
            e.name_lc = e.name.to_lowercase();
            let mut h = String::new();
            for part in std::iter::once(&e.id)
                .chain(std::iter::once(&e.summary))
                .chain(&e.keywords)
                .chain(&e.categories)
                .chain(&e.packages)
            {
                h.push_str(&part.to_lowercase());
                h.push('\n');
            }
            e.haystack_lc = h;
            for p in &e.packages {
                by_package.entry(p.clone()).or_insert(i);
            }
        }
        Self { apps, by_package }
    }

    #[must_use]
    pub fn apps(&self) -> &[AppEntry] {
        &self.apps
    }

    /// The application a repository package ships, if the catalog has a card.
    #[must_use]
    pub fn by_package(&self, package: &str) -> Option<&AppEntry> {
        self.by_package.get(package).map(|&i| &self.apps[i])
    }

    /// Entries matching a lower-cased query, best first (rank, then name).
    #[must_use]
    pub fn find(&self, query_lc: &str) -> Vec<(&AppEntry, u8)> {
        let tokens: Vec<&str> = query_lc.split_whitespace().collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(&AppEntry, u8)> = self
            .apps
            .iter()
            .filter_map(|e| e.rank(query_lc, &tokens).map(|r| (e, r)))
            .collect();
        hits.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.name_lc.cmp(&b.0.name_lc)));
        hits
    }
}

impl AppEntry {
    /// 0 exact name, 1 name prefix, 2 word prefix, 3 name contains,
    /// 4 id/keyword/summary/category/package contains, 5 every token somewhere.
    fn rank(&self, q: &str, tokens: &[&str]) -> Option<u8> {
        let n = &self.name_lc;
        if n == q {
            return Some(0);
        }
        if n.starts_with(q) {
            return Some(1);
        }
        if n.split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(q))
        {
            return Some(2);
        }
        if n.contains(q) {
            return Some(3);
        }
        if self.haystack_lc.contains(q) {
            return Some(4);
        }
        tokens
            .iter()
            .all(|t| n.contains(t) || self.haystack_lc.contains(t))
            .then_some(5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comp(id: &str, name: &str, pkg: Option<&str>, fref: Option<&str>) -> Component {
        Component {
            id: id.into(),
            name: name.into(),
            summary: format!("{name} summary"),
            package: pkg.map(Into::into),
            flatpak_ref: fref.map(Into::into),
            ..Component::default()
        }
    }

    #[test]
    fn same_id_across_sources_is_one_entry() {
        let idx = Index::build(vec![
            (
                Source::Repo,
                vec![comp("org.x.App", "App", Some("app"), None)],
            ),
            (
                Source::Flatpak {
                    remote: "flathub".into(),
                    installation: "user".into(),
                },
                vec![comp(
                    "org.x.app.desktop",
                    "App",
                    None,
                    Some("app/org.x.App/x86_64/stable"),
                )],
            ),
        ]);
        assert_eq!(idx.apps().len(), 1);
        assert_eq!(idx.apps()[0].packages, ["app"]);
        assert_eq!(idx.apps()[0].flatpaks.len(), 1);
    }

    #[test]
    fn rank_orders_exact_prefix_contains() {
        let idx = Index::build(vec![(
            Source::Repo,
            vec![
                comp("c", "Big Foo", Some("c"), None),
                comp("b", "Foobar", Some("b"), None),
                comp("a", "Foo", Some("a"), None),
            ],
        )]);
        let names: Vec<_> = idx
            .find("foo")
            .iter()
            .map(|(e, _)| e.name.clone())
            .collect();
        assert_eq!(names, ["Foo", "Foobar", "Big Foo"]);
    }
}
