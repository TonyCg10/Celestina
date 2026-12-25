//! The settings page's vault and package actions: what each one runs on a
//! worker and what the page shows when it answers.

use std::path::PathBuf;

use berilo_core::package::{Package, PackageError, Permission, SitePattern};
use celestina_app::{AppCx, FileFilter};

use super::{library_dir, Browser, Host, Message};
use crate::{
    copy,
    packages::{
        store::{Broken, Pending, Store},
        Packages,
    },
    ui::{
        settings::{
            AddedLine, InstallShown, PackageRow, PermLine, UpdateShown, VaultOff,
            VaultSettingsShown,
        },
        Effect,
    },
    vault::panel::{Off, Status},
};

/// `App::chosen` tags of the two package dialogs.
pub(super) const CHOOSE_PACKAGE_FILE: u32 = 0x5041_4b31;
pub(super) const CHOOSE_PACKAGE_FOLDER: u32 = 0x5041_4b32;

/// The profile's installed packages, read on a worker.
pub struct LoadedPackages {
    /// The profile they were read for.
    pub profile: berilo_core::ProfileId,
    pub loaded: Vec<crate::packages::Loaded>,
    pub broken: Vec<Broken>,
}

impl std::fmt::Debug for LoadedPackages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "LoadedPackages({} loaded, {} broken)",
            self.loaded.len(),
            self.broken.len()
        )
    }
}

fn pattern_text(pattern: &SitePattern) -> String {
    match pattern {
        SitePattern::All => copy::PKG_ALL_SITES.to_owned(),
        SitePattern::Host { https: true, host } => host.clone(),
        SitePattern::Host { https: false, host } => format!("http://{host}"),
        SitePattern::Subdomains(site) => format!("*.{site}"),
    }
}

/// The install sheet for a staged package.
fn install_shown(package: &Package, development: bool, profile: &str) -> InstallShown {
    let manifest = &package.manifest;
    let styles_only = package.styles_only();
    let mut can = if styles_only {
        vec![PermLine {
            icon: "eye",
            title: copy::PKG_CAN_LOOK.into(),
            detail: copy::PKG_CAN_LOOK_DETAIL.into(),
            risky: false,
        }]
    } else {
        vec![
            PermLine {
                icon: "eye",
                title: copy::PKG_CAN_READ.into(),
                detail: copy::PKG_CAN_READ_DETAIL.into(),
                risky: false,
            },
            PermLine {
                icon: "globe",
                title: copy::PKG_CAN_SEND.into(),
                detail: copy::PKG_CAN_SEND_DETAIL.into(),
                risky: true,
            },
        ]
    };
    if manifest.permissions.contains(&Permission::Storage) {
        can.push(PermLine {
            icon: "save",
            title: copy::PKG_CAN_STORE.into(),
            detail: copy::PKG_CAN_STORE_DETAIL.into(),
            risky: false,
        });
    }
    let source = if development {
        copy::PKG_FROM_FOLDER
    } else {
        copy::PKG_FROM_FILE
    };
    InstallShown {
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        source: format!("{source} \u{b7} {}", manifest.author),
        from_house: false,
        styles_only,
        sites: package.grants().0.iter().map(pattern_text).collect(),
        can,
        cannot: copy::PKG_CANNOT.into(),
        profile: profile.to_owned(),
    }
}

fn row(loaded: &crate::packages::Loaded) -> PackageRow {
    let m = &loaded.package.manifest;
    PackageRow {
        id: m.id.clone(),
        name: format!("{} {}", m.name, m.version),
        detail: copy::pkg_detail(&m.author, m.sites.len()),
    }
}

impl<E: Host> Browser<E> {
    fn store(&self) -> Option<PathBuf> {
        library_dir(&self.data, &self.profile.id.0)
    }

    /// Reads the profile's packages again (start, and after any change).
    pub(super) fn load_packages(&self) {
        let (Some(sender), Some(dir)) = (self.sender.as_ref(), self.store()) else {
            return;
        };
        let profile = self.profile.id.clone();
        let _ = celestina_app::worker::spawn_worker(
            "berilo-packages",
            sender,
            move || {
                let (loaded, broken) = Store::new(dir).load();
                LoadedPackages {
                    profile,
                    loaded,
                    broken,
                }
            },
            |loaded| Message::PackagesLoaded(Box::new(loaded)),
        );
    }

    pub(super) fn packages_loaded(&mut self, packages: LoadedPackages) {
        for broken in &packages.broken {
            eprintln!("berilo: package {} left out: {}", broken.id, broken.error);
        }
        let (house, _) = Packages::house();
        self.pkg_shown.house = house.loaded().iter().map(row).collect();
        self.pkg_shown.user = packages.loaded.iter().map(row).collect();
        self.pkg_shown
            .user
            .extend(packages.broken.iter().map(|b| PackageRow {
                id: b.id.clone(),
                name: b.id.clone(),
                detail: copy::PKG_BROKEN.to_owned(),
            }));
        self.guard
            .set_packages(Packages::house_and(packages.loaded));
        self.ui.set_packages(self.pkg_shown.clone());
    }

    fn stage(&self, path: PathBuf, folder: bool) {
        let (Some(sender), Some(dir)) = (self.sender.as_ref(), self.store()) else {
            return;
        };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-package-check",
            sender,
            move || {
                let store = Store::new(dir);
                let staged = if folder {
                    path.parent()
                        .map_or(Err(PackageError::BadPath(String::new())), |p| {
                            store.stage_folder(p)
                        })
                } else {
                    store.stage_archive(&path)
                };
                (staged, folder)
            },
            |(staged, folder)| Message::PackageStaged(Box::new(staged), folder),
        );
    }

    /// A dialog answered for one of the package buttons.
    pub(super) fn package_chosen(&mut self, tag: u32, paths: Vec<PathBuf>) {
        if let Some(path) = paths.into_iter().next() {
            self.stage(path, tag == CHOOSE_PACKAGE_FOLDER);
        }
    }

    pub(super) fn package_staged(&mut self, staged: Result<Pending, PackageError>, folder: bool) {
        let pending = match staged {
            Ok(pending) => pending,
            Err(error) => {
                eprintln!("berilo: package refused: {error}");
                return;
            }
        };
        self.discard_pending();
        match &pending.update {
            Some(added) if !added.is_empty() => {
                let mut lines: Vec<AddedLine> = added
                    .sites
                    .iter()
                    .map(|s| AddedLine {
                        text: format!("{}: {}", copy::PKG_NEW_SITE, pattern_text(s)),
                        risky: true,
                    })
                    .collect();
                if !added.permissions.is_empty() {
                    lines.push(AddedLine {
                        text: copy::PKG_NEW_PERMISSION.into(),
                        risky: false,
                    });
                }
                if added.scripts {
                    lines.push(AddedLine {
                        text: copy::PKG_NEW_SCRIPTS.into(),
                        risky: true,
                    });
                }
                let m = &pending.package.manifest;
                let old = self
                    .pkg_shown
                    .user
                    .iter()
                    .find(|r| r.id == m.id)
                    .and_then(|r| r.name.rsplit(' ').next().map(str::to_owned))
                    .unwrap_or_default();
                self.pkg_shown.update = Some(UpdateShown {
                    name: m.name.clone(),
                    old,
                    new: m.version.clone(),
                    added: lines,
                });
            }
            _ => {
                self.pkg_shown.install =
                    Some(install_shown(&pending.package, folder, &self.profile.name));
            }
        }
        self.pkg_pending = Some(pending);
        self.ui.set_packages(self.pkg_shown.clone());
    }

    fn discard_pending(&mut self) {
        let (Some(pending), Some(dir)) = (self.pkg_pending.take(), self.store()) else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("berilo-package-drop".into())
            .spawn(move || Store::new(dir).discard(pending));
    }

    /// Install, update, remove: on a worker, then the list is read again.
    fn change_packages(&mut self, change: impl FnOnce(&Store) + Send + 'static) {
        self.pkg_shown.install = None;
        self.pkg_shown.update = None;
        self.ui.set_packages(self.pkg_shown.clone());
        let (Some(sender), Some(dir)) = (self.sender.as_ref(), self.store()) else {
            return;
        };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-package-change",
            sender,
            move || change(&Store::new(dir)),
            |()| Message::PackagesChanged,
        );
    }

    /// The vault section as the settings page draws it.
    pub(super) fn vault_settings(&self) -> VaultSettingsShown {
        let account = self.vault.account();
        match (self.vault.status, &account.email) {
            (Status::Off(Off::Missing), _) => VaultSettingsShown::Off(VaultOff::Missing),
            (Status::Off(Off::Version), _) => VaultSettingsShown::Off(VaultOff::Version),
            (Status::Off(Off::Config), _) => VaultSettingsShown::Off(VaultOff::Config),
            (_, Some(email)) => VaultSettingsShown::Connected {
                email: email.clone(),
                lock_minutes: account.lock_minutes,
            },
            (_, None) => VaultSettingsShown::NotSetUp {
                email_draft: String::new(),
            },
        }
    }

    /// The settings page's vault and package effects; `true` when handled.
    pub(super) fn settings_effect(&mut self, effect: &Effect, cx: &mut AppCx<'_>) -> bool {
        let outs = match effect {
            Effect::VaultConnect(email) => self.vault.connect(email),
            Effect::VaultLockNow => self.vault.lock_now(),
            Effect::VaultDisconnect => self.vault.disconnect(),
            Effect::VaultLockAfter(minutes) => self.vault.configure(Some(*minutes)),
            Effect::VaultReset => self.vault.configure(None),
            Effect::PackageInstallFile => {
                let filter = FileFilter {
                    name: copy::PKG_FILE_FILTER.into(),
                    globs: vec!["*.zip".into()],
                };
                cx.choose_open_filtered(false, filter, CHOOSE_PACKAGE_FILE);
                return true;
            }
            Effect::PackageInstallFolder => {
                let filter = FileFilter {
                    name: copy::PKG_MANIFEST_FILTER.into(),
                    globs: vec![berilo_core::package::MANIFEST.into()],
                };
                cx.choose_open_filtered(false, filter, CHOOSE_PACKAGE_FOLDER);
                return true;
            }
            Effect::PackageConfirm | Effect::PackageUpdate => {
                if let Some(pending) = self.pkg_pending.take() {
                    self.change_packages(move |store| {
                        if let Err(error) = store.install(pending) {
                            eprintln!("berilo: package install failed: {error}");
                        }
                    });
                }
                return true;
            }
            Effect::PackageCancel | Effect::PackageKeepOld => {
                self.discard_pending();
                self.pkg_shown.install = None;
                self.pkg_shown.update = None;
                self.ui.set_packages(self.pkg_shown.clone());
                return true;
            }
            Effect::PackageRemove(id) => {
                let id = id.clone();
                self.change_packages(move |store| {
                    if let Err(error) = store.remove(&id) {
                        eprintln!("berilo: package removal failed: {error}");
                    }
                });
                return true;
            }
            _ => return false,
        };
        self.vault_outs(outs);
        true
    }
}

#[cfg(test)]
mod tests {
    use berilo_core::package::Origin;

    use super::*;

    fn package(extra: &str) -> Result<Package, Box<dyn std::error::Error>> {
        let text = format!(
            "id = \"x\"\nname = \"X\"\nversion = \"1.3\"\nauthor = \"ana\"\nsites = [\"https://a.example/*\", \"https://*.b.example/*\"]\n{extra}"
        );
        Ok(Package::from_manifest(&text, Origin::User)?)
    }

    #[test]
    fn a_script_package_says_it_can_send_what_it_reads() -> Result<(), Box<dyn std::error::Error>> {
        let shown = install_shown(&package("scripts = [\"m.js\"]\n")?, false, "Personal");
        assert!(!shown.styles_only);
        assert!(shown
            .can
            .iter()
            .any(|l| l.title == copy::PKG_CAN_SEND && l.risky));
        assert_eq!(shown.sites, ["a.example", "*.b.example"]);
        assert!(shown.source.starts_with(copy::PKG_FROM_FILE));
        Ok(())
    }

    #[test]
    fn a_styles_package_is_the_lower_class() -> Result<(), Box<dyn std::error::Error>> {
        let shown = install_shown(
            &package("styles = [\"a.css\"]\npermissions = [\"storage\"]\n")?,
            true,
            "Trabajo",
        );
        assert!(shown.styles_only);
        let titles: Vec<&str> = shown.can.iter().map(|l| l.title.as_str()).collect();
        assert_eq!(titles, [copy::PKG_CAN_LOOK, copy::PKG_CAN_STORE]);
        assert!(shown.source.starts_with(copy::PKG_FROM_FOLDER));
        Ok(())
    }
}
