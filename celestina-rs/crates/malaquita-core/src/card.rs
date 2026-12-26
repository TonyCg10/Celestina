//! Technical card: the `-Si`/`-Qi` fields of a package without an AppStream card.

use serde::{Deserialize, Serialize};

use crate::alpm_read::{InstallReason, PkgInfo};

/// What the package page shows for a package the catalog has no card for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechnicalCard {
    pub name: String,
    pub version: String,
    pub description: String,
    pub url: Option<String>,
    pub licenses: Vec<String>,
    pub repo: Option<String>,
    pub installed: bool,
    pub download_size: u64,
    pub installed_size: u64,
    pub depends: Vec<String>,
    pub optional_deps: Vec<String>,
    pub required_by: Vec<String>,
    pub optional_for: Vec<String>,
    /// Empty unless the package is installed.
    pub files: Vec<String>,
    pub install_reason: Option<InstallReason>,
    pub build_date: i64,
    pub install_date: Option<i64>,
    pub packager: Option<String>,
}

impl From<PkgInfo> for TechnicalCard {
    fn from(p: PkgInfo) -> Self {
        let files = if p.installed { p.files } else { Vec::new() };
        Self {
            name: p.name,
            version: p.version,
            description: p.description,
            url: p.url,
            licenses: p.licenses,
            repo: p.repo,
            installed: p.installed,
            download_size: p.download_size,
            installed_size: p.installed_size,
            depends: p.depends,
            optional_deps: p.optdepends,
            required_by: p.required_by,
            optional_for: p.optional_for,
            files,
            install_reason: if p.installed { p.reason } else { None },
            build_date: p.build_date,
            install_date: p.install_date,
            packager: p.packager,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(installed: bool) -> PkgInfo {
        PkgInfo {
            name: "foo".into(),
            version: "1-1".into(),
            installed,
            files: vec!["usr/bin/foo".into()],
            reason: Some(InstallReason::Dependency),
            optdepends: vec!["bar: extra".into()],
            ..PkgInfo::default()
        }
    }

    #[test]
    fn files_and_reason_only_when_installed() {
        let c = TechnicalCard::from(info(true));
        assert_eq!(c.files, ["usr/bin/foo"]);
        assert_eq!(c.install_reason, Some(InstallReason::Dependency));
        assert_eq!(c.optional_deps, ["bar: extra"]);
        let c = TechnicalCard::from(info(false));
        assert!(c.files.is_empty());
        assert_eq!(c.install_reason, None);
    }
}
