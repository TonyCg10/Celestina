//! The settings page's vault and package actions: what each one runs on a
//! worker and what the page shows when it answers.

use std::{path::PathBuf, time::SystemTime};

use berilo_core::package::{Package, PackageError, Permission, SitePattern};
use celestina_app::{AppCx, FileFilter};

use super::{data, library_dir, Browser, Host, Message};
use crate::{
    blocker::update,
    copy,
    packages::{
        store::{Broken, Pending, Store},
        Packages,
    },
    prefs::{ActionId, LiveId},
    prefs_ui::{self, Event},
    ui::{
        settings::{
            AddedLine, InstallShown, OwnShown, PackageRow, PermLine, UpdateShown, VaultOff,
            VaultSettingsShown,
        },
        Effect,
    },
    vault::menu::{Off, Status},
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
    /// Looks for lists to fetch off the UI thread; `ListsDue` fetches them.
    pub(super) fn fetch_lists(&self, force: bool) {
        let (Some(sender), Some((dir, blocker))) = (&self.sender, &self.lists) else {
            return;
        };
        let (dir, config) = (dir.clone(), blocker.config());
        let _ = celestina_app::worker::spawn_worker(
            "berilo-lists-due",
            sender,
            move || update::due(&dir, &config, SystemTime::now(), force),
            Message::ListsDue,
        );
    }

    pub(super) fn read_list_status(&self) {
        let (Some(sender), Some((dir, blocker))) = (&self.sender, &self.lists) else {
            return;
        };
        let (dir, config) = (dir.clone(), blocker.config());
        let _ = celestina_app::worker::spawn_worker(
            "berilo-lists-status",
            sender,
            move || update::updated_when(&dir, &config),
            Message::ListsStatus,
        );
    }

    /// Ends the busy state once no fetch is in flight.
    pub(super) fn lists_answered(&mut self) {
        self.lists_busy = self.updater.as_ref().is_some_and(|u| !u.idle());
        self.show_blocker();
    }

    /// What the blocker's rows say that the settings file does not.
    pub(super) fn show_blocker(&mut self) {
        let failed = self.lists.as_ref().map(|(_, b)| b.failed());
        self.ui.set_blocker(prefs_ui::BlockerShown {
            sites: self.guard.blocking_off_sites(),
            failed: failed.unwrap_or_default(),
            busy: self.lists_busy,
            updated: self.lists_when.clone(),
        });
    }

    fn block_site(&mut self, site: &str, off: bool) -> Vec<Effect> {
        let tasks = self.guard.set_blocking_site(site, off);
        self.show_blocker();
        self.run_tasks(tasks)
    }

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
            (Status::Off(Off::Server), _) => VaultSettingsShown::Off(VaultOff::Server),
            (status, Some(email)) => VaultSettingsShown::Connected {
                email: email.clone(),
                own: self.vault.managed().then(|| OwnShown {
                    kind: self.vault.own(),
                    open: status == Status::Open,
                    busy: account.working,
                    notice: self.vault.own_notice(),
                }),
            },
            (_, None) => VaultSettingsShown::NotSetUp {
                email_draft: String::new(),
            },
        }
    }

    /// What the settings page asks beyond changing a value. Later consumers
    /// fill the empty arms.
    pub(super) fn settings_asks(&mut self, event: Event, cx: &mut AppCx<'_>) -> Vec<Effect> {
        match event {
            Event::ReadSearch => {
                let text = cx.field_text(prefs_ui::SEARCH).unwrap_or("").to_owned();
                self.ui.settings_search(&text);
            }
            Event::Submit => {
                return self
                    .ui
                    .settings_submit(&|field| cx.field_text(field).map(str::to_owned));
            }
            // The toolkit has no folder chooser yet: the path is typed.
            Event::ChooseFolder(id) => return self.ui.settings_type(id),
            Event::Action(action) => match action {
                ActionId::VaultNever => self.forget_never(),
                ActionId::ForgetPagers => self.forget_pagers(),
                ActionId::TranslateAlways => self.rule_adding(),
                ActionId::TranslateNever => return self.never_adding(),
                ActionId::HomeRestore => self.profile.settings.home_hidden.clear(),
                ActionId::DarkSites => {
                    return self.ui.open_dark_sites(self.guard.dark_sites());
                }
                ActionId::PermissionSites => {
                    return self.ui.open_permission_sites(&self.guard.site_rows());
                }
                ActionId::BlockerSites => {
                    self.show_blocker();
                    return self.ui.open_blocker_sites();
                }
                ActionId::ListsNow => {
                    self.lists_busy = true;
                    self.show_blocker();
                    self.fetch_lists(true);
                }
                ActionId::ClearHistory | ActionId::FactoryReset => {
                    return self.ui.open_data(action);
                }
                ActionId::SiteData => {
                    if self.read_sites() {
                        return self.ui.open_data(action);
                    }
                }
                ActionId::Export => {
                    cx.choose_save(copy::EXPORT_NAME, None, data::CHOOSE_EXPORT);
                }
                ActionId::Import => {
                    let filter = FileFilter {
                        name: copy::IMPORT_FILTER.into(),
                        globs: vec!["*.toml".into()],
                    };
                    cx.choose_open_filtered(false, filter, data::CHOOSE_IMPORT);
                }
                // The page's own effects and sheets never arrive here.
                ActionId::DefaultBrowser
                | ActionId::ImportBrowsers
                | ActionId::BarOrder
                | ActionId::NeverSleep
                | ActionId::Engines
                | ActionId::OwnLists
                | ActionId::OwnRules
                | ActionId::CookieSites
                | ActionId::PackageBlocked => {}
            },
            Event::Live(LiveId::ProfilePackages, on) => {
                self.profile.settings.packages_off = !on;
                self.guard.set_packages_on(on);
            }
            Event::ListAdd(ActionId::BlockerSites, typed) => {
                return typed
                    .first()
                    .map_or_else(Vec::new, |site| self.block_site(site, true));
            }
            Event::ListRemove(ActionId::BlockerSites, site) => {
                return self.block_site(&site, false);
            }
            Event::ListRemove(ActionId::SiteData, site) => {
                self.clear_site(&site);
            }
            Event::ListExtra(
                action @ (ActionId::ClearHistory | ActionId::Import | ActionId::FactoryReset),
                i,
            ) => return self.data_extra(action, i),
            Event::ListRemove(ActionId::DarkSites, site) => {
                let tasks = self.guard.set_dark_site(&site, None);
                self.ui.set_dark_sites(self.guard.dark_sites());
                return self.run_tasks(tasks);
            }
            Event::ListRemove(ActionId::PermissionSites, key) => {
                let tasks = self.guard.forget_site_row(Some(&key));
                return self.run_tasks(tasks);
            }
            Event::ListExtra(ActionId::PermissionSites, _) => {
                let tasks = self.guard.forget_site_row(None);
                return self.run_tasks(tasks);
            }
            Event::ListAdd(..) | Event::ListRemove(..) | Event::ListExtra(..) => {}
            // Turned into effects by the page's own state.
            Event::Changed(_) | Event::Menu(..) | Event::Languages(_) | Event::Fill(..) => {}
        }
        Vec::new()
    }

    /// The settings page's vault and package effects; `true` when handled.
    pub(super) fn settings_effect(&mut self, effect: &Effect, cx: &mut AppCx<'_>) -> bool {
        let outs = match effect {
            Effect::VaultConnect(email) => self.vault.connect(email),
            Effect::VaultLockNow => self.vault.lock_now(),
            Effect::VaultDisconnect => self.vault.disconnect(),
            Effect::VaultAskOwn => self.vault.ask_own_for_settings(),
            Effect::VaultOwnSet => self.vault.own_set(),
            Effect::VaultOwnRemove => self.vault.own_remove(),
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
