// language-contract: product-copy
//! The scripted machine of `MALAQUITA_FAKE=1`: a small catalog (Firefox in the repositories
//! and Flathub, an app only in Flathub, a package with no card, one AUR package) that touches
//! neither the system nor the network, and records what the window asks of it.

use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};

use celestina_updates::{Origin as UpdateOrigin, Package, Snapshot};
use malaquita_core::{
    alpm_read::{InstallReason, PackageDb, PkgInfo},
    aur::{AurError, AurInfo, AurRow},
    catalog::{index::Source as Origin, Catalog, Component, FlatpakRef},
    cleanup::{CleanItem, CleanRow, Disabled, RowId},
    flatpak::{Installation, InstalledApp, Permissions, Ref},
    history::{Action, Change, FlatpakChange, Kind, Transaction},
    install::HelperState,
    news::NewsItem,
    run::RunEvent,
};
use malaquita_proto::{Event, Outcome, Stage};

use crate::{
    history::HistoryRead,
    installed::InstalledData,
    jobs::Step,
    maintenance::MaintenanceRead,
    panel::run::Control,
    source::{FlatpakFacts, Library, Source},
    updates::UpdatesRead,
};

pub const FIREFOX_FLATPAK: &str = "app/org.mozilla.firefox/x86_64/stable";
pub const OBSIDIAN_FLATPAK: &str = "app/md.obsidian.Obsidian/x86_64/stable";
pub const GODOT_FLATPAK: &str = "app/org.godotengine.Godot/x86_64/stable";
pub const AUR_PACKAGE: &str = "firefox-nightly-bin";

fn component(
    id: &str,
    name: &str,
    summary: &str,
    categories: &[&str],
    package: Option<&str>,
    flatpak_ref: Option<&str>,
) -> Component {
    Component {
        id: id.to_owned(),
        name: name.to_owned(),
        summary: summary.to_owned(),
        keywords: Vec::new(),
        categories: categories.iter().map(|c| (*c).to_owned()).collect(),
        icon: None,
        package: package.map(str::to_owned),
        flatpak_ref: flatpak_ref.map(str::to_owned),
    }
}

/// The scripted catalog.
pub fn catalog() -> Catalog {
    let repo = vec![
        component(
            "org.mozilla.firefox.desktop",
            "Firefox",
            "Navegador web",
            &["Network"],
            Some("firefox"),
            None,
        ),
        component(
            "org.gimp.GIMP.desktop",
            "GIMP",
            "Editor de imágenes",
            &["Graphics"],
            Some("gimp"),
            None,
        ),
        component(
            "blender.desktop",
            "Blender",
            "Modelado y animación 3D",
            &["Graphics", "AudioVideo"],
            Some("blender"),
            None,
        ),
    ];
    let flathub = vec![
        component(
            "org.mozilla.firefox",
            "Firefox",
            "Navegador web",
            &["Network"],
            None,
            Some(FIREFOX_FLATPAK),
        ),
        component(
            "md.obsidian.Obsidian",
            "Obsidian",
            "Notas enlazadas en archivos de texto",
            &["Office"],
            None,
            Some(OBSIDIAN_FLATPAK),
        ),
        component(
            "org.godotengine.Godot",
            "Godot",
            "Motor de videojuegos 2D y 3D",
            &["Development", "Game"],
            None,
            Some(GODOT_FLATPAK),
        ),
    ];
    Catalog::from_parts(vec![
        (Origin::Repo, repo),
        (
            Origin::Flatpak {
                remote: "flathub".to_owned(),
                installation: "system".to_owned(),
            },
            flathub,
        ),
    ])
}

fn package(name: &str, repo: &str, description: &str, installed: bool) -> PkgInfo {
    PkgInfo {
        name: name.to_owned(),
        version: "1.0-1".to_owned(),
        description: description.to_owned(),
        repo: Some(repo.to_owned()),
        installed,
        download_size: 12 * 1024 * 1024,
        installed_size: 40 * 1024 * 1024,
        reason: installed.then_some(InstallReason::Explicit),
        ..PkgInfo::default()
    }
}

/// The scripted package databases.
pub struct ScriptedDb {
    packages: Vec<PkgInfo>,
}

impl ScriptedDb {
    pub fn new() -> ScriptedDb {
        let mut firefox = package(
            "firefox",
            "extra",
            "Standalone web browser from mozilla.org",
            false,
        );
        firefox.version = "134.0-1".to_owned();
        firefox.download_size = 70 * 1024 * 1024;
        firefox.installed_size = 250 * 1024 * 1024;
        firefox.depends = ["gtk3", "dbus-glib", "ffmpeg", "libpulse>=16"]
            .map(str::to_owned)
            .to_vec();
        let mut ripgrep = package(
            "ripgrep",
            "extra",
            "A search tool that combines the usability of ag with the raw speed of grep",
            true,
        );
        ripgrep.files = vec!["usr/bin/rg".to_owned()];
        ripgrep.required_by = vec!["fzf".to_owned()];
        ripgrep.optdepends = vec!["pcre2: -P support".to_owned()];
        ripgrep.licenses = vec!["MIT".to_owned()];
        ripgrep.url = Some("https://github.com/BurntSushi/ripgrep".to_owned());
        ScriptedDb {
            packages: vec![
                firefox,
                package("gimp", "extra", "GNU Image Manipulation Program", true),
                package(
                    "blender",
                    "extra",
                    "A fully integrated 3D graphics creation suite",
                    false,
                ),
                ripgrep,
                package("fireplace", "extra", "A cozy terminal fireplace", false),
                package(
                    "gtk3",
                    "extra",
                    "GObject-based multi-platform GUI toolkit",
                    true,
                ),
                package(
                    "libpulse",
                    "extra",
                    "A featureful, general-purpose sound server",
                    true,
                ),
                package("dbus-glib", "extra", "GLib bindings for D-Bus", false),
                package(
                    "ffmpeg",
                    "extra",
                    "Complete solution to record, convert and stream audio and video",
                    false,
                ),
            ],
        }
    }
}

impl Default for ScriptedDb {
    fn default() -> Self {
        ScriptedDb::new()
    }
}

impl PackageDb for ScriptedDb {
    fn search(&self, query: &str) -> Vec<PkgInfo> {
        let query = query.to_lowercase();
        self.packages
            .iter()
            .filter(|p| {
                query.split_whitespace().all(|word| {
                    p.name.to_lowercase().contains(word)
                        || p.description.to_lowercase().contains(word)
                })
            })
            .cloned()
            .collect()
    }

    fn info(&self, name: &str) -> Option<PkgInfo> {
        self.packages.iter().find(|p| p.name == name).cloned()
    }

    fn installed(&self) -> Vec<PkgInfo> {
        self.packages
            .iter()
            .filter(|p| p.installed)
            .cloned()
            .collect()
    }
}

/// The scripted source: answers from the data above, records what it is asked to do.
#[derive(Default)]
pub struct Scripted {
    barita: Mutex<Vec<String>>,
    /// Hides the AUR, as a machine with no paru does.
    no_paru: bool,
    /// What each step of a job plays, in order; a step past the script plays nothing and is `Done`.
    script: Mutex<VecDeque<(Vec<RunEvent>, Outcome)>>,
    steps: Mutex<Vec<Step>>,
    launched: Mutex<Vec<String>>,
    helper: Mutex<Option<HelperState>>,
    updates: Mutex<Option<UpdatesRead>>,
    flatpak_installed: Mutex<HashSet<(String, String)>>,
    /// Steps take a moment, so a window running on this machine shows a progress.
    animated: bool,
}

impl Scripted {
    pub fn new() -> Scripted {
        Scripted::default()
    }

    /// A scripted machine with no `paru`.
    #[must_use]
    pub fn without_paru(mut self) -> Scripted {
        self.no_paru = true;
        self
    }

    /// Steps take a moment and report progress, for `MALAQUITA_FAKE=1`.
    #[must_use]
    pub fn animated(mut self) -> Scripted {
        self.animated = true;
        self
    }

    /// The next step plays `events` and ends `outcome`.
    pub fn script_step(&self, events: Vec<RunEvent>, outcome: Outcome) {
        lock(&self.script).push_back((events, outcome));
    }

    /// The steps run so far.
    pub fn steps_run(&self) -> Vec<Step> {
        lock(&self.steps).clone()
    }

    /// What was opened or launched: `url:…`, `review:…`, `terminal`.
    pub fn launched(&self) -> Vec<String> {
        lock(&self.launched).clone()
    }

    /// Makes the helper look `state`.
    pub fn set_helper(&self, state: HelperState) {
        *lock(&self.helper) = Some(state);
    }

    /// Marks the Flatpak application `id` as installed in `installation`.
    pub fn set_flatpak_installed(&self, id: &str, installation: &str) {
        lock(&self.flatpak_installed).insert((id.to_owned(), installation.to_owned()));
    }

    /// Replaces the pending updates.
    pub fn set_updates(&self, read: UpdatesRead) {
        *lock(&self.updates) = Some(read);
    }

    /// The applications Barita was opened on.
    pub fn barita_opens(&self) -> Vec<String> {
        lock(&self.barita).clone()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn aur_row() -> AurRow {
    AurRow {
        name: AUR_PACKAGE.to_owned(),
        version: "2026.12.24-1".to_owned(),
        description: "Firefox, compilación nocturna (binario)".to_owned(),
        votes: Some(812),
        installed: false,
        out_of_date: false,
    }
}

impl Source for Scripted {
    fn load(&self) -> Library {
        Library { catalog: catalog() }
    }

    fn db(&self) -> Result<Box<dyn PackageDb>, String> {
        Ok(Box::new(ScriptedDb::new()))
    }

    fn aur_available(&self) -> bool {
        !self.no_paru
    }

    fn aur_search(&self, query: &str) -> Result<Vec<AurRow>, AurError> {
        if self.no_paru {
            return Err(AurError::NoParu);
        }
        let query = query.to_lowercase();
        let row = aur_row();
        Ok(
            if query.split_whitespace().all(|word| {
                row.name.contains(word) || row.description.to_lowercase().contains(word)
            }) {
                vec![row]
            } else {
                Vec::new()
            },
        )
    }

    fn aur_info(&self, name: &str) -> Option<AurInfo> {
        (name == AUR_PACKAGE && !self.no_paru).then(|| AurInfo {
            name: AUR_PACKAGE.to_owned(),
            version: "2026.12.24-1".to_owned(),
            description: aur_row().description,
            url: Some("https://www.mozilla.org/firefox/channel/desktop/".to_owned()),
            licenses: vec!["MPL-2.0".to_owned()],
            depends: vec!["gtk3".to_owned(), "dbus-glib".to_owned()],
            votes: Some(812),
            maintainer: Some("someone".to_owned()),
            out_of_date: None,
        })
    }

    fn flatpak_installed(&self) -> HashSet<(String, String)> {
        lock(&self.flatpak_installed).clone()
    }

    fn flatpak_facts(&self, reference: &FlatpakRef) -> FlatpakFacts {
        let permissions = Permissions {
            network: true,
            sockets: vec!["wayland".to_owned(), "pulseaudio".to_owned()],
            devices: vec!["dri".to_owned()],
            filesystems: if reference.reference == OBSIDIAN_FLATPAK {
                vec!["home".to_owned()]
            } else {
                vec!["xdg-download".to_owned()]
            },
            session_bus: vec!["org.freedesktop.Notifications".to_owned()],
            system_bus: Vec::new(),
        };
        FlatpakFacts {
            download: Some(85_400_000),
            installed: Some(270_300_000),
            permissions: Some(permissions),
        }
    }

    fn screenshot(&self, _url: &str) -> Option<PathBuf> {
        None
    }

    fn installed(&self) -> Result<InstalledData, String> {
        let mut packages = ScriptedDb::new().installed();
        let mut old = package("libold", "extra", "An old library nothing uses", true);
        old.reason = Some(InstallReason::Dependency);
        old.installed_size = 5 * 1024 * 1024;
        let mut ninja = package(
            "xdg-ninja",
            "extra",
            "Checks your home for unwanted files",
            true,
        );
        ninja.repo = None;
        packages.extend([old, ninja]);
        Ok(InstalledData {
            packages,
            orphans: HashSet::from(["libold".to_owned()]),
            flatpaks: vec![InstalledApp {
                id: "org.mozilla.firefox".to_owned(),
                name: "Firefox".to_owned(),
                version: "134.0".to_owned(),
                origin: "flathub".to_owned(),
                installation: "system".to_owned(),
            }],
        })
    }

    fn updates(&self) -> UpdatesRead {
        if let Some(read) = lock(&self.updates).clone() {
            return read;
        }
        let pending = |name: &str, from: &str, to: &str, origin| Package {
            name: name.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            origin,
        };
        UpdatesRead {
            snapshot: Snapshot {
                packages: vec![
                    pending("linux", "6.12.1-1", "6.12.2-1", UpdateOrigin::Repo),
                    pending("firefox", "133.0-1", "134.0-1", UpdateOrigin::Repo),
                    pending("xdg-ninja", "0.2-3", "0.2-4", UpdateOrigin::Aur),
                    pending(
                        "org.mozilla.firefox",
                        "133.0",
                        "134.0",
                        UpdateOrigin::Flatpak,
                    ),
                ],
                checked_at_unix: Some(1),
                failed_at_unix: None,
            },
            news: vec![NewsItem {
                title: "Cambio en el formato de los archivos .pacnew".to_owned(),
                link: "https://archlinux.org/news/pacnew-change/".to_owned(),
                published: 1,
            }],
            news_failed: false,
        }
    }

    fn history(&self) -> HistoryRead {
        let change = |name: &str, action, from: Option<&str>, to: Option<&str>| Change {
            name: name.to_owned(),
            action,
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
        };
        HistoryRead {
            transactions: vec![
                Transaction {
                    started: 1_766_000_000,
                    ended: Some(1_766_000_060),
                    kind: Kind::Upgrade,
                    packages: vec![
                        change(
                            "linux",
                            Action::Upgraded,
                            Some("6.12.1-1"),
                            Some("6.12.2-1"),
                        ),
                        change(
                            "firefox",
                            Action::Upgraded,
                            Some("133.0-1"),
                            Some("134.0-1"),
                        ),
                    ],
                },
                Transaction {
                    started: 1_766_100_000,
                    ended: Some(1_766_100_010),
                    kind: Kind::Install,
                    packages: vec![change("ripgrep", Action::Installed, None, Some("14.1-1"))],
                },
            ],
            flatpak: vec![FlatpakChange {
                time: "20 dic 10:02".to_owned(),
                change: "deploy update".to_owned(),
                id: "org.mozilla.firefox".to_owned(),
                branch: "stable".to_owned(),
                installation: "system".to_owned(),
                remote: "flathub".to_owned(),
            }],
        }
    }

    fn maintenance(&self) -> MaintenanceRead {
        let item = |label: &str, size: u64, selected: bool| CleanItem {
            label: label.to_owned(),
            path: None,
            size,
            owner: None,
            selected,
        };
        let row = |id, items: Vec<CleanItem>, selected| CleanRow {
            id,
            size: items.iter().map(|i| i.size).sum(),
            items,
            selected,
            disabled: None,
            root: None,
        };
        let mut paru = row(
            RowId::ParuCache,
            vec![CleanItem {
                path: Some(PathBuf::from("/home/x/.cache/paru/clone/old-bin")),
                ..item("old-bin", 4 << 20, true)
            }],
            true,
        );
        paru.root = Some(PathBuf::from("/home/x/.cache/paru/clone"));
        let mut user = row(
            RowId::UserCache,
            vec![CleanItem {
                path: Some(PathBuf::from("/home/x/.cache/mesa_shader_cache")),
                ..item("mesa_shader_cache", 200 << 20, false)
            }],
            false,
        );
        user.root = Some(PathBuf::from("/home/x/.cache"));
        let mut journal = row(RowId::Journal, Vec::new(), false);
        journal.size = 90 << 20;
        journal.disabled = Some(Disabled::BelowThreshold);
        MaintenanceRead {
            rows: vec![
                row(
                    RowId::PacmanCache,
                    vec![
                        item("a-1.pkg.tar.zst", 80 << 20, true),
                        item("b-1.pkg.tar.zst", 20 << 20, true),
                    ],
                    true,
                ),
                paru,
                row(RowId::Orphans, vec![item("libold", 5 << 20, true)], true),
                row(
                    RowId::FlatpakRuntimes,
                    vec![item("org.gnome.Platform 47", 600 << 20, true)],
                    true,
                ),
                journal,
                user,
            ],
            runtimes: vec![(
                Installation::System,
                Ref {
                    id: "org.gnome.Platform".to_owned(),
                    branch: "47".to_owned(),
                },
            )],
        }
    }

    fn helper_state(&self) -> HelperState {
        lock(&self.helper).clone().unwrap_or(HelperState::Ready)
    }

    fn run_step(&self, step: &Step, _control: &Control, sink: &mut dyn FnMut(RunEvent)) -> Outcome {
        lock(&self.steps).push(step.clone());
        if let Some((events, outcome)) = lock(&self.script).pop_front() {
            events.into_iter().for_each(&mut *sink);
            return outcome;
        }
        if self.animated {
            for done in 1..=5u32 {
                std::thread::sleep(Duration::from_millis(350));
                sink(RunEvent::Event(Event::Progress {
                    stage: Stage::Download,
                    package: "firefox".to_owned(),
                    done,
                    total: 5,
                    bytes: u64::from(done) * 1_000_000,
                }));
            }
        }
        Outcome::Done
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        lock(&self.launched).push(format!("url:{url}"));
        Ok(())
    }

    fn open_review(&self, pkgbase: &str) -> Result<(), String> {
        lock(&self.launched).push(format!("review:{pkgbase}"));
        Ok(())
    }

    fn terminal_update(&self) -> Result<(), String> {
        lock(&self.launched).push("terminal".to_owned());
        Ok(())
    }

    fn open_in_barita(&self, app_id: &str) -> Result<(), String> {
        lock(&self.barita).push(app_id.to_owned());
        Ok(())
    }

    fn open_profile(&self, profile: &str) -> Result<(), String> {
        lock(&self.barita).push(format!("calisto:{profile}"));
        Ok(())
    }
}
