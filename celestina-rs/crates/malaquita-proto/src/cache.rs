//! The package-cache rule: keep the two newest versions of each package and
//! drop the rest with the partial downloads. One owner for the helper's
//! removal and for Mantenimiento's sizing.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// One file of the cache directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheFile {
    pub path: PathBuf,
    pub size: u64,
    pub kind: CacheKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheKind {
    /// A package file or its detached signature.
    Package { name: String, version: String },
    /// A download that did not finish.
    Partial,
}

impl CacheFile {
    /// Classifies a file by its name. `None` for anything else, which the
    /// cache rule never touches.
    #[must_use]
    pub fn classify(path: PathBuf, size: u64) -> Option<Self> {
        let file = path.file_name()?.to_str()?;
        let kind = if file.ends_with(".part") || file.starts_with("download-") {
            CacheKind::Partial
        } else {
            let base = file.strip_suffix(".sig").unwrap_or(file);
            let stem = base.split(".pkg.tar").next().filter(|s| *s != base)?;
            let (name, version) = split_package_stem(stem)?;
            CacheKind::Package {
                name: name.to_owned(),
                version: version.to_owned(),
            }
        };
        Some(Self { path, size, kind })
    }
}

/// `name-[epoch:]pkgver-pkgrel-arch` into `(name, [epoch:]pkgver-pkgrel)`.
fn split_package_stem(stem: &str) -> Option<(&str, &str)> {
    let without_arch = &stem[..stem.rfind('-')?];
    let rel_at = without_arch.rfind('-')?;
    let ver_at = without_arch[..rel_at].rfind('-')?;
    let (name, version) = (&stem[..ver_at], &without_arch[ver_at + 1..]);
    (!name.is_empty()).then_some((name, version))
}

/// The files the rule keeps: for each package name, every file (package and
/// signature, any architecture) of its `keep` newest versions. Partial
/// downloads are never kept.
#[must_use]
pub fn plan_keep(files: &[CacheFile], keep: usize) -> Vec<CacheFile> {
    partition(files, keep).0
}

/// The files the rule removes: the complement of [`plan_keep`].
#[must_use]
pub fn plan_remove(files: &[CacheFile], keep: usize) -> Vec<CacheFile> {
    partition(files, keep).1
}

fn partition(files: &[CacheFile], keep: usize) -> (Vec<CacheFile>, Vec<CacheFile>) {
    let mut versions: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for file in files {
        if let CacheKind::Package { name, version } = &file.kind {
            versions.entry(name).or_default().push(version);
        }
    }
    let mut newest: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, mut list) in versions {
        list.sort_by(|a, b| vercmp(b, a));
        list.dedup();
        list.truncate(keep);
        newest.insert(name, list);
    }
    let (mut kept, mut removed) = (Vec::new(), Vec::new());
    for file in files {
        let keeps = match &file.kind {
            CacheKind::Partial => false,
            CacheKind::Package { name, version } => newest
                .get(name.as_str())
                .is_some_and(|list| list.contains(&version.as_str())),
        };
        if keeps {
            kept.push(file.clone())
        } else {
            removed.push(file.clone())
        }
    }
    (kept, removed)
}

/// libalpm's `alpm_pkg_vercmp`: `[epoch:]version[-release]`.
#[must_use]
pub fn vercmp(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    let (ea, va, ra) = parse_evr(a);
    let (eb, vb, rb) = parse_evr(b);
    rpmvercmp(ea, eb)
        .then_with(|| rpmvercmp(va, vb))
        .then_with(|| match (ra, rb) {
            (Some(ra), Some(rb)) => rpmvercmp(ra, rb),
            _ => Ordering::Equal,
        })
}

fn parse_evr(text: &str) -> (&str, &str, Option<&str>) {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let (epoch, rest) = if text[digits..].starts_with(':') {
        (&text[..digits], &text[digits + 1..])
    } else {
        ("0", text)
    };
    let epoch = if epoch.is_empty() { "0" } else { epoch };
    match rest.rfind('-') {
        Some(at) => (epoch, &rest[..at], Some(&rest[at + 1..])),
        None => (epoch, rest, None),
    }
}

fn rpmvercmp(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (start_a, start_b) = (i, j);
        while i < a.len() && !a[i].is_ascii_alphanumeric() {
            i += 1;
        }
        while j < b.len() && !b[j].is_ascii_alphanumeric() {
            j += 1;
        }
        if i >= a.len() || j >= b.len() {
            break;
        }
        if i - start_a != j - start_b {
            return if i - start_a < j - start_b {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let (seg_a, seg_b) = (i, j);
        let numeric = a[i].is_ascii_digit();
        let same = |byte: &u8| {
            if numeric {
                byte.is_ascii_digit()
            } else {
                byte.is_ascii_alphabetic()
            }
        };
        while i < a.len() && same(&a[i]) {
            i += 1;
        }
        while j < b.len() && same(&b[j]) {
            j += 1;
        }
        if seg_b == j {
            return if numeric {
                Ordering::Greater
            } else {
                Ordering::Less
            };
        }
        let (mut one, mut two) = (&a[seg_a..i], &b[seg_b..j]);
        if numeric {
            while one.first() == Some(&b'0') {
                one = &one[1..];
            }
            while two.first() == Some(&b'0') {
                two = &two[1..];
            }
            match one.len().cmp(&two.len()) {
                Ordering::Equal => {}
                other => return other,
            }
        }
        match one.cmp(two) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    if i >= a.len() && j >= b.len() {
        return Ordering::Equal;
    }
    let alpha_b = b.get(j).is_some_and(u8::is_ascii_alphabetic);
    let alpha_a = a.get(i).is_some_and(u8::is_ascii_alphabetic);
    if (i >= a.len() && !alpha_b) || alpha_a {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> CacheFile {
        CacheFile::classify(PathBuf::from(format!("/var/cache/pacman/pkg/{name}")), size)
            .expect("classifiable")
    }

    fn names(files: &[CacheFile]) -> Vec<String> {
        files
            .iter()
            .filter_map(|f| f.path.file_name()?.to_str().map(str::to_owned))
            .collect()
    }

    #[test]
    fn keeps_the_two_newest_versions() {
        let files = vec![
            file("foo-1.0-1-x86_64.pkg.tar.zst", 10),
            file("foo-1.1-1-x86_64.pkg.tar.zst", 10),
            file("foo-1.2-1-x86_64.pkg.tar.zst", 10),
            file("foo-1.2-1-x86_64.pkg.tar.zst.sig", 1),
            file("foo-1.0-1-x86_64.pkg.tar.zst.sig", 1),
        ];
        assert_eq!(
            names(&plan_keep(&files, 2)),
            [
                "foo-1.1-1-x86_64.pkg.tar.zst",
                "foo-1.2-1-x86_64.pkg.tar.zst",
                "foo-1.2-1-x86_64.pkg.tar.zst.sig"
            ]
        );
        assert_eq!(
            names(&plan_remove(&files, 2)),
            [
                "foo-1.0-1-x86_64.pkg.tar.zst",
                "foo-1.0-1-x86_64.pkg.tar.zst.sig"
            ]
        );
    }

    #[test]
    fn an_epoch_outranks_a_longer_version() {
        let files = vec![
            file("foo-2:1.0-1-x86_64.pkg.tar.zst", 1),
            file("foo-9.9-1-x86_64.pkg.tar.zst", 1),
            file("foo-9.8-1-x86_64.pkg.tar.zst", 1),
        ];
        assert_eq!(
            names(&plan_remove(&files, 2)),
            ["foo-9.8-1-x86_64.pkg.tar.zst"]
        );
    }

    #[test]
    fn split_packages_with_dashes_in_the_name_stay_apart() {
        let files = vec![
            file("lib32-foo-1.0-1-x86_64.pkg.tar.zst", 1),
            file("lib32-foo-1.1-1-x86_64.pkg.tar.zst", 1),
            file("lib32-foo-1.2-1-x86_64.pkg.tar.zst", 1),
            file("foo-1.0-1-x86_64.pkg.tar.zst", 1),
            file("foo-debug-1.0-1-x86_64.pkg.tar.zst", 1),
        ];
        assert_eq!(
            names(&plan_remove(&files, 2)),
            ["lib32-foo-1.0-1-x86_64.pkg.tar.zst"]
        );
    }

    #[test]
    fn partial_downloads_always_go_and_strangers_are_ignored() {
        let partial = file("foo-1.0-1-x86_64.pkg.tar.zst.part", 5);
        assert_eq!(partial.kind, CacheKind::Partial);
        assert_eq!(
            names(&plan_keep(std::slice::from_ref(&partial), 2)),
            Vec::<String>::new()
        );
        assert_eq!(plan_remove(&[partial], 2).len(), 1);
        assert!(CacheFile::classify(PathBuf::from("/var/cache/pacman/pkg/notes.txt"), 1).is_none());
    }

    #[test]
    fn same_version_in_two_architectures_counts_once() {
        let files = vec![
            file("foo-1.0-1-x86_64.pkg.tar.zst", 1),
            file("foo-1.0-1-any.pkg.tar.zst", 1),
            file("foo-0.9-1-any.pkg.tar.zst", 1),
        ];
        assert!(plan_remove(&files, 2).is_empty());
    }

    #[test]
    fn vercmp_matches_libalpm() {
        use Ordering::{Equal, Greater, Less};
        let cases = [
            ("1.0", "1.0", Equal),
            ("1.0-1", "1.0-2", Less),
            ("1.0.1", "1.0", Greater),
            ("1.0a", "1.0", Less),
            ("1.0", "1.0a", Greater),
            ("1.0rc1", "1.0", Less),
            ("1:0.5", "9.9", Greater),
            ("1.0-1", "1.0", Equal),
            ("1.10", "1.9", Greater),
            ("1.01", "1.1", Equal),
            ("1..0", "1.0", Greater),
            ("2:1.0-1", "1:9.0-1", Greater),
            ("1.0+r5", "1.0", Greater),
        ];
        for (a, b, expected) in cases {
            assert_eq!(vercmp(a, b), expected, "{a} vs {b}");
            assert_eq!(vercmp(b, a), expected.reverse(), "{b} vs {a}");
        }
    }
}
