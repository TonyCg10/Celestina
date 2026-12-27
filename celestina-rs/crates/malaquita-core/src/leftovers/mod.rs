//! Restos: which folders of the home an application leaves behind, why they are offered and
//! whether they come marked. Pure: the machine arrives as a [`World`], the disk as a [`Disk`].

mod desktop;
mod protected;
pub mod store;
pub mod trash;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use calisto_client::footprint::{FootprintItem, WriterKind};

pub use desktop::{parse_desktop, DesktopEntry};
pub use protected::{element, is_document, is_protected, Root, ROOTS};

use crate::cleanup::{Fs, RealFs};

/// Where the home of an isolated `AppImage` sits, under the home.
pub const BOX_HOMES: &str = ".local/share/calisto/homes";
/// The prefix of the homes of isolated applications.
pub const BOX_PREFIX: &str = "org.calisto.run.";

/// What identifies an installed or targeted application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identity {
    /// A pacman package; `base` is its pkgbase, and packages of one base count as one.
    Package {
        name: String,
        base: String,
    },
    Flatpak {
        id: String,
    },
    /// An `AppImage` of Calisto by its name.
    AppImage {
        name: String,
    },
}

/// One application with what its desktop entries say of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub identity: Identity,
    /// The name a person knows it by.
    pub display: String,
    pub desktops: Vec<DesktopEntry>,
    /// Package names it replaces or provides: a package gone under one of them is this one.
    pub aliases: Vec<String>,
}

impl App {
    #[must_use]
    pub fn package(name: &str, base: &str) -> App {
        App {
            identity: Identity::Package {
                name: name.to_owned(),
                base: base.to_owned(),
            },
            display: name.to_owned(),
            desktops: Vec::new(),
            aliases: Vec::new(),
        }
    }

    #[must_use]
    pub fn flatpak(id: &str, display: &str) -> App {
        App {
            identity: Identity::Flatpak { id: id.to_owned() },
            display: display.to_owned(),
            desktops: Vec::new(),
            aliases: Vec::new(),
        }
    }

    #[must_use]
    pub fn appimage(name: &str, display: &str) -> App {
        App {
            identity: Identity::AppImage {
                name: name.to_owned(),
            },
            display: display.to_owned(),
            desktops: Vec::new(),
            aliases: Vec::new(),
        }
    }

    /// Whether this is the application `other` names; a split package is only itself.
    #[must_use]
    pub fn is(&self, other: &Identity) -> bool {
        match (&self.identity, other) {
            (Identity::Package { name: a, .. }, Identity::Package { name: b, .. }) => a == b,
            (a, b) => a == b,
        }
    }
}

/// What is installed. What could not be read says so, and nothing is judged gone from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct World {
    pub home: PathBuf,
    pub apps: Vec<App>,
    /// The package database was read.
    pub packages_known: bool,
    /// `flatpak list` answered.
    pub flatpaks_known: bool,
    /// The names of Calisto's `AppImage`s and profiles; `None` when it could not be asked.
    pub boxes: Option<BTreeSet<String>>,
    /// The programs `PATH` resolves to: a folder holding one is not offered.
    pub commands: Vec<PathBuf>,
    /// More folders of desktop entries than the fixed ones: [`application_dirs`].
    pub desktop_dirs: Vec<PathBuf>,
    /// The packages this removal takes, or took: none of them holds a folder back.
    pub leaving: BTreeSet<String>,
}

impl World {
    /// Every rule is relative to the home: an empty or relative one gives nothing.
    fn usable(&self) -> bool {
        self.home.is_absolute()
    }

    fn holds_command(&self, folder: &Path) -> bool {
        self.commands
            .iter()
            .any(|command| command != folder && command.starts_with(folder))
    }

    /// Both lists of installed applications were read.
    fn complete(&self) -> bool {
        self.packages_known && self.flatpaks_known
    }
}

/// The folders desktop entries are installed in: the person's and the system's data folders,
/// as `XDG_DATA_HOME` and `XDG_DATA_DIRS` give them, the standard ones and Flatpak's exports.
#[must_use]
pub fn application_dirs(
    home: &Path,
    data_home: Option<&std::ffi::OsStr>,
    data_dirs: Option<&std::ffi::OsStr>,
) -> Vec<PathBuf> {
    let own = data_home.map(PathBuf::from).filter(|dir| dir.is_absolute());
    let extra = data_dirs
        .map(|dirs| std::env::split_paths(dirs).collect::<Vec<_>>())
        .unwrap_or_default();
    let users: Vec<PathBuf> = std::iter::once(home.join(".local/share"))
        .chain(own)
        .collect();
    users
        .iter()
        .flat_map(|dir| [dir.clone(), dir.join("flatpak/exports/share")])
        .chain(extra)
        .chain(
            [
                "/usr/local/share",
                "/usr/share",
                "/var/lib/flatpak/exports/share",
            ]
            .map(PathBuf::from),
        )
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("applications"))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Every program in the folders of `path_var`, and where each one really is.
#[must_use]
pub fn path_commands(path_var: &std::ffi::OsStr) -> Vec<PathBuf> {
    let mut all = BTreeSet::new();
    for dir in std::env::split_paths(path_var).filter(|dir| dir.is_absolute()) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(real) = std::fs::canonicalize(&path) {
                all.insert(real);
            }
            all.insert(path);
        }
    }
    all.into_iter().collect()
}

/// The reads of the disk the rules need.
pub trait Disk {
    /// Whether something is there; a link is not followed.
    fn exists(&self, path: &Path) -> bool;
    /// Whether it is a folder; a link is not one.
    fn is_dir(&self, path: &Path) -> bool;
    /// The direct children of a folder.
    fn children(&self, dir: &Path) -> Vec<PathBuf>;
    /// Bytes under `path`, links not followed.
    fn size(&self, path: &Path) -> u64;
}

/// The real disk.
#[derive(Clone, Copy, Debug, Default)]
pub struct RealDisk;

impl Disk for RealDisk {
    fn exists(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }

    fn is_dir(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
    }

    fn children(&self, dir: &Path) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = RealFs
            .read_dir(dir)
            .map(|entries| entries.into_iter().map(|e| e.path).collect())
            .unwrap_or_default();
        all.sort();
        all
    }

    fn size(&self, path: &Path) -> u64 {
        RealFs.tree_size(path)
    }
}

/// How a row's name matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    /// The desktop file's own name or its program.
    Launcher(String),
    /// Its `Name`.
    Name(String),
    /// Its `StartupWMClass`.
    Window(String),
}

/// Why a folder is in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// The application made it; `since` is the first time seen.
    Created {
        since: String,
    },
    /// The application only writes in it.
    Wrote {
        since: String,
    },
    /// The home of an isolated `AppImage`.
    Home,
    /// `~/.var/app/<id>`.
    Sandbox,
    /// The exact name of the package.
    Package(String),
    FlatpakId(String),
    /// A word of a desktop entry; `exact` when the case matches too.
    Similar {
        word: Word,
        exact: bool,
    },
    /// Another installed application writes it or claims it.
    Shared(String),
    /// A folder of the person's documents.
    Documents,
    /// A match too weak to act on alone: a removal only `pacman.log` tells of, or a name in a
    /// root of loose files.
    Weak(Box<Evidence>),
}

/// The chip of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    Observed,
    Home,
    Sandbox,
    ByName,
    Doubtful,
    Shared,
    Documents,
}

impl Evidence {
    #[must_use]
    pub fn chip(&self) -> Chip {
        match self {
            Evidence::Created { .. } | Evidence::Wrote { .. } => Chip::Observed,
            Evidence::Home => Chip::Home,
            Evidence::Sandbox => Chip::Sandbox,
            Evidence::Package(_) | Evidence::FlatpakId(_) => Chip::ByName,
            Evidence::Similar { .. } | Evidence::Weak(_) => Chip::Doubtful,
            Evidence::Shared(_) => Chip::Shared,
            Evidence::Documents => Chip::Documents,
        }
    }

    /// Whether the person may mark it.
    #[must_use]
    pub fn selectable(&self) -> bool {
        !matches!(self, Evidence::Shared(_) | Evidence::Documents)
    }
}

/// One folder of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    /// The application it is listed under.
    pub app: String,
    pub evidence: Evidence,
    /// `None` for a folder of documents, which is not measured.
    pub bytes: Option<u64>,
    /// Whether the row comes marked.
    pub marked: bool,
}

/// The roots whose children are loose files.
const LOOSE: [&str; 4] = [
    ".config/autostart",
    ".config/systemd/user",
    ".local/share/applications",
    ".local/bin",
];

/// The loose roots whose files carry an extension that is not part of the name.
const WITH_EXTENSION: [&str; 3] = [
    ".config/autostart",
    ".config/systemd/user",
    ".local/share/applications",
];

fn directly_under(home: &Path, path: &Path, roots: &[&str]) -> bool {
    roots
        .iter()
        .any(|root| path.parent() == Some(home.join(root).as_path()))
}

/// A name match found at `path`, weakened where a name alone says little.
fn by_name(home: &Path, path: &Path, evidence: Evidence) -> Evidence {
    if directly_under(home, path, &LOOSE) {
        Evidence::Weak(Box::new(evidence))
    } else {
        evidence
    }
}

/// Whether `item` or another item of its folder holds documents.
fn holds_documents(inventory: &[FootprintItem], path: &Path) -> bool {
    inventory
        .iter()
        .any(|item| item.documents && Path::new(&item.path) == path)
}

/// `path` as the person reads it, `~/…` under the home.
#[must_use]
pub fn shown(home: &Path, path: &Path) -> String {
    path.strip_prefix(home).map_or_else(
        |_| path.display().to_string(),
        |rest| format!("~/{}", rest.display()),
    )
}

/// The name an element is matched by: without a leading dot, and without the extension in the
/// roots of desktop entries and units.
fn stem(home: &Path, path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = name.strip_prefix('.').unwrap_or(&name);
    let name = if directly_under(home, path, &WITH_EXTENSION) {
        [".desktop", ".service", ".timer", ".socket"]
            .iter()
            .find_map(|ext| name.strip_suffix(ext))
            .unwrap_or(name)
    } else {
        name
    };
    name.to_owned()
}

/// A package name as its folders spell it.
fn plain_package(name: &str) -> &str {
    name.strip_suffix("-bin")
        .or_else(|| name.strip_suffix("-git"))
        .unwrap_or(name)
}

/// Why `app`'s name claims an element called `stem`, strongest first.
fn name_match(app: &App, stem: &str) -> Option<Evidence> {
    let same = |other: &str| other.eq_ignore_ascii_case(stem);
    match &app.identity {
        Identity::Package { name, base } => {
            if same(name) || same(plain_package(name)) || same(plain_package(base)) {
                return Some(Evidence::Package(name.clone()));
            }
        }
        Identity::Flatpak { id } => {
            if same(id) {
                return Some(Evidence::FlatpakId(id.clone()));
            }
        }
        Identity::AppImage { .. } => {}
    }
    let mut loose = None;
    for entry in &app.desktops {
        let words = [
            Some(Word::Launcher(entry.id.clone())),
            entry.program.clone().map(Word::Launcher),
            entry.name.clone().map(Word::Name),
            entry.wm_class.clone().map(Word::Window),
        ];
        for word in words.into_iter().flatten() {
            let (Word::Launcher(text) | Word::Name(text) | Word::Window(text)) = &word;
            if text == stem {
                return Some(Evidence::Similar { word, exact: true });
            }
            if loose.is_none() && same(text) {
                loose = Some(Evidence::Similar { word, exact: false });
            }
        }
    }
    loose
}

/// Whether `item` was written by `app`.
fn wrote(app: &App, item: &FootprintItem) -> bool {
    let own = match &app.identity {
        Identity::Package { name, base } => item
            .package
            .as_ref()
            .is_some_and(|p| p == name || p == base),
        Identity::Flatpak { id } => {
            item.writer.kind == WriterKind::Flatpak && &item.writer.id == id
        }
        Identity::AppImage { .. } => false,
    };
    own || item.writer.kind == WriterKind::Desktop
        && app.desktops.iter().any(|d| d.id == item.writer.id)
}

/// What the rules look up by, built once per list.
struct Index<'a> {
    world: &'a World,
    packages: BTreeMap<&'a str, &'a App>,
}

impl<'a> Index<'a> {
    fn new(world: &'a World) -> Index<'a> {
        let mut packages: BTreeMap<&str, &App> = world
            .apps
            .iter()
            .filter_map(|app| match &app.identity {
                Identity::Package { name, .. } => Some((name.as_str(), app)),
                _ => None,
            })
            .collect();
        for app in &world.apps {
            for alias in &app.aliases {
                packages.entry(alias).or_insert(app);
            }
        }
        Index { world, packages }
    }

    /// The installed application behind `item`.
    fn writer(&self, item: &FootprintItem) -> Option<&'a App> {
        match (&item.package, &item.writer.kind) {
            (Some(package), _) => self.packages.get(package.as_str()).copied(),
            (None, WriterKind::Flatpak | WriterKind::Desktop) => {
                self.world.apps.iter().find(|app| wrote(app, item))
            }
            _ => None,
        }
    }

    /// Whether the writer of `item`, which no installed application is, is known to be gone.
    fn absent(&self, disk: &dyn Disk, item: &FootprintItem) -> bool {
        let id = &item.writer.id;
        match (&item.package, &item.writer.kind) {
            (Some(_), _) => self.world.packages_known,
            (None, WriterKind::Flatpak) => self.world.flatpaks_known,
            (None, WriterKind::Exe) => Path::new(id).is_absolute() && !disk.exists(Path::new(id)),
            (None, WriterKind::Desktop) => {
                self.world.complete()
                    && application_dirs(&self.world.home, None, None)
                        .iter()
                        .chain(&self.world.desktop_dirs)
                        .all(|dir| !disk.exists(&dir.join(format!("{id}.desktop"))))
            }
            _ => false,
        }
    }

    /// The application outside `targets` that writes or claims `path`; a writer that cannot be
    /// told and is not known to be gone counts too.
    fn other(
        &self,
        disk: &dyn Disk,
        inventory: &[FootprintItem],
        path: &Path,
        targets: &[&App],
    ) -> Option<String> {
        let ours = |app: &App| {
            targets.iter().any(|t| t.is(&app.identity))
                || matches!(&app.identity, Identity::Package { name, .. }
                    if self.world.leaving.contains(name))
        };
        let written = inventory
            .iter()
            .filter(|item| Path::new(&item.path) == path)
            .filter(|item| !targets.iter().any(|t| wrote(t, item)))
            .find_map(|item| match self.writer(item) {
                Some(app) => (!ours(app)).then(|| app.display.clone()),
                None => (!self.absent(disk, item)).then(|| {
                    Path::new(&item.writer.id).file_name().map_or_else(
                        || item.writer.id.clone(),
                        |n| n.to_string_lossy().into_owned(),
                    )
                }),
            });
        if written.is_some() {
            return written;
        }
        let stem = stem(&self.world.home, path);
        // A folder named after a package that goes is not claimed through a shared pkgbase.
        let named = targets
            .iter()
            .filter_map(|target| match &target.identity {
                Identity::Package { name, .. } => Some(name),
                _ => None,
            })
            .chain(&self.world.leaving)
            .any(|name| {
                name.eq_ignore_ascii_case(&stem) || plain_package(name).eq_ignore_ascii_case(&stem)
            });
        self.world
            .apps
            .iter()
            .filter(|app| !ours(app))
            .find(|app| match &app.identity {
                Identity::Package { name, .. } if named => {
                    let mut alone = (*app).clone();
                    alone.identity = Identity::Package {
                        name: name.clone(),
                        base: name.clone(),
                    };
                    name_match(&alone, &stem).is_some()
                }
                _ => name_match(app, &stem).is_some(),
            })
            .map(|app| app.display.clone())
    }
}

/// The candidate paths of the roots: every direct child, documents and protected ones out.
fn elements(home: &Path, disk: &dyn Disk) -> Vec<PathBuf> {
    ROOTS
        .iter()
        .flat_map(|root| disk.children(&root.under(home)))
        .filter(|path| element(home, path) && !is_document(home, path))
        .filter(|path| !is_protected(home, path, None))
        .collect()
}

/// The home of the isolated `AppImage` `name`.
#[must_use]
pub fn box_home(home: &Path, name: &str) -> PathBuf {
    home.join(BOX_HOMES).join(format!("{BOX_PREFIX}{name}"))
}

/// What the removal of `targets` offers: the folders they created, wrote or are named after,
/// computed while they are still installed. Only what is on disk; protected ones never.
#[must_use]
pub fn removal(
    world: &World,
    disk: &dyn Disk,
    inventory: &[FootprintItem],
    targets: &[App],
) -> Vec<Found> {
    if !world.usable() {
        return Vec::new();
    }
    let index = Index::new(world);
    let home = &world.home;
    // A package whose sibling of the same base stays is matched by its own name only.
    let targets: Vec<App> = targets
        .iter()
        .map(|target| {
            let mut target = target.clone();
            if let Identity::Package { name, base } = &mut target.identity {
                let stays = world.apps.iter().any(|app| {
                    matches!(&app.identity, Identity::Package { name: n, base: b }
                    if b == base
                        && !world.leaving.contains(n)
                        && !targets.iter().any(|t| {
                            matches!(&t.identity, Identity::Package { name, .. } if name == n)
                        }))
                });
                if stays {
                    base.clone_from(name);
                }
            }
            target
        })
        .collect();
    let all_targets: Vec<&App> = targets.iter().collect();
    let candidates = elements(home, disk);
    let mut taken = BTreeSet::new();
    let mut found = Vec::new();
    for target in &targets {
        let mut paths: BTreeSet<PathBuf> = BTreeSet::new();
        for item in inventory.iter().filter(|item| wrote(target, item)) {
            let path = PathBuf::from(&item.path);
            if element(home, &path) && disk.exists(&path) {
                paths.insert(path);
            }
        }
        for path in &candidates {
            if name_match(target, &stem(home, path)).is_some() {
                paths.insert(path.clone());
            }
        }
        let sandbox = match &target.identity {
            Identity::Flatpak { id } => Some(home.join(".var/app").join(id)),
            _ => None,
        };
        let own_home = match &target.identity {
            Identity::AppImage { name } => Some((name.clone(), box_home(home, name))),
            _ => None,
        };
        paths.extend(
            sandbox
                .clone()
                .filter(|p| element(home, p) && disk.exists(p)),
        );
        if let Some((_, path)) = &own_home {
            if disk.exists(path) {
                paths.insert(path.clone());
            }
        }
        for path in paths {
            let own_box = own_home
                .as_ref()
                .filter(|(_, p)| *p == path)
                .map(|(name, _)| name.as_str());
            if is_protected(home, &path, own_box)
                || world.holds_command(&path)
                || !taken.insert(path.clone())
            {
                continue;
            }
            let mine: Vec<&FootprintItem> = inventory
                .iter()
                .filter(|item| Path::new(&item.path) == path && wrote(target, item))
                .collect();
            let documents = is_document(home, &path) || holds_documents(inventory, &path);
            let evidence = if documents {
                Evidence::Documents
            } else if own_box.is_some() {
                Evidence::Home
            } else if let Some(other) = index.other(disk, inventory, &path, &all_targets) {
                Evidence::Shared(other)
            } else if let Some(item) = mine
                .iter()
                .filter(|i| i.created)
                .min_by_key(|i| &i.first_seen)
            {
                Evidence::Created {
                    since: item.first_seen.clone(),
                }
            } else if sandbox.as_deref() == Some(path.as_path()) {
                Evidence::Sandbox
            } else {
                match name_match(target, &stem(home, &path)) {
                    Some(strong @ (Evidence::Package(_) | Evidence::FlatpakId(_))) => {
                        by_name(home, &path, strong)
                    }
                    weak => match mine.iter().min_by_key(|i| &i.first_seen) {
                        Some(item) => Evidence::Wrote {
                            since: item.first_seen.clone(),
                        },
                        None => match weak {
                            Some(weak) => by_name(home, &path, weak),
                            None => continue,
                        },
                    },
                }
            };
            // What was made for it is only taken as its own when the name says so too.
            let named = name_match(target, &stem(home, &path)).is_some();
            let marked = world.complete() && comes_marked(disk, &path, &evidence, named);
            found.push(row(disk, path, target.display.clone(), evidence, marked));
        }
    }
    found
}

/// Whether a row comes marked; `named` says the folder carries the application's name.
fn comes_marked(disk: &dyn Disk, path: &Path, evidence: &Evidence, named: bool) -> bool {
    match evidence {
        Evidence::Created { .. } => named && disk.is_dir(path),
        Evidence::Home | Evidence::Sandbox | Evidence::Package(_) | Evidence::FlatpakId(_) => true,
        _ => false,
    }
}

fn row(disk: &dyn Disk, path: PathBuf, app: String, evidence: Evidence, marked: bool) -> Found {
    let bytes = (evidence != Evidence::Documents).then(|| disk.size(&path));
    Found {
        path,
        app,
        evidence,
        bytes,
        marked,
    }
}

/// What applications already removed left: observed folders with no installed writer,
/// sandboxes and isolated homes without an application, and folders named after a package
/// `pacman.log` gives as removed. A folder with no known owner is not listed.
#[must_use]
pub fn leftovers(
    world: &World,
    disk: &dyn Disk,
    inventory: &[FootprintItem],
    removed: &[String],
) -> Vec<Found> {
    if !world.packages_known || !world.usable() {
        return Vec::new();
    }
    let index = Index::new(world);
    let home = &world.home;
    let installed_flatpak = |id: &str| {
        world
            .apps
            .iter()
            .any(|app| matches!(&app.identity, Identity::Flatpak { id: other } if other == id))
    };
    // The owner an observed item had, when that owner is known to be gone.
    let gone = |item: &FootprintItem| -> Option<String> {
        match (&item.package, &item.writer.kind) {
            (Some(package), _) => {
                (!index.packages.contains_key(package.as_str())).then(|| package.clone())
            }
            (None, WriterKind::Flatpak) if world.flatpaks_known => {
                (!installed_flatpak(&item.writer.id)).then(|| item.writer.id.clone())
            }
            _ => None,
        }
    };
    let mut found: BTreeMap<PathBuf, Found> = BTreeMap::new();
    let mut add = |path: PathBuf, app: String, evidence: Evidence| {
        if world.holds_command(&path) {
            return;
        }
        let stem = stem(home, &path);
        let named =
            stem.eq_ignore_ascii_case(&app) || stem.eq_ignore_ascii_case(plain_package(&app));
        let marked = world.complete() && comes_marked(disk, &path, &evidence, named);
        found
            .entry(path.clone())
            .or_insert_with(|| row(disk, path, app, evidence, marked));
    };
    for item in inventory {
        let path = PathBuf::from(&item.path);
        let Some(owner) = gone(item) else {
            continue;
        };
        if holds_documents(inventory, &path)
            || !element(home, &path)
            || is_document(home, &path)
            || is_protected(home, &path, None)
            || !disk.exists(&path)
        {
            continue;
        }
        let evidence = match index.other(disk, inventory, &path, &[]) {
            Some(other) => Evidence::Shared(other),
            None => inventory
                .iter()
                .filter(|i| i.path == item.path && i.created && gone(i).is_some())
                .map(|i| &i.first_seen)
                .min()
                .map_or_else(
                    || Evidence::Wrote {
                        since: item.first_seen.clone(),
                    },
                    |since| Evidence::Created {
                        since: since.clone(),
                    },
                ),
        };
        add(path, owner, evidence);
    }
    if world.flatpaks_known {
        for path in disk.children(&home.join(".var/app")) {
            let id = stem(home, &path);
            if element(home, &path)
                && !installed_flatpak(&id)
                && !is_protected(home, &path, None)
                && index.other(disk, inventory, &path, &[]).is_none()
            {
                add(path, id, Evidence::Sandbox);
            }
        }
    }
    if let Some(boxes) = &world.boxes {
        for path in disk.children(&home.join(BOX_HOMES)) {
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_prefix(BOX_PREFIX))
                .map(str::to_owned)
            else {
                continue;
            };
            let installed = world.apps.iter().any(
                |app| matches!(&app.identity, Identity::AppImage { name: other } if *other == name),
            );
            if !installed && !boxes.contains(&name) && !is_protected(home, &path, Some(&name)) {
                add(path, name, Evidence::Home);
            }
        }
    }
    for path in elements(home, disk) {
        let stem = stem(home, &path);
        let named = removed.iter().find(|name| {
            !index.packages.contains_key(name.as_str())
                && (stem.eq_ignore_ascii_case(name)
                    || stem.eq_ignore_ascii_case(plain_package(name)))
        });
        if let Some(name) = named {
            if index.other(disk, inventory, &path, &[]).is_none() {
                let logged = Evidence::Package(name.clone());
                add(path, name.clone(), Evidence::Weak(Box::new(logged)));
            }
        }
    }
    found.into_values().collect()
}

/// Why a folder is not moved after all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("the path is not a folder an application leaves behind")]
    NotAnElement,
    #[error("the path is protected")]
    Protected,
    #[error("the path holds documents")]
    Documents,
    #[error("it holds a program on the PATH")]
    Command,
    #[error("an installed application writes or claims it")]
    Shared,
    #[error("what is installed could not be read")]
    Unknown,
    #[error("it is no longer there")]
    Gone,
}

/// The check made just before a folder is moved, on a `world` read after the uninstall.
///
/// # Errors
/// [`Refusal`] with why it stays.
pub fn recheck(
    world: &World,
    disk: &dyn Disk,
    inventory: &[FootprintItem],
    path: &Path,
) -> Result<(), Refusal> {
    if !world.usable() {
        return Err(Refusal::Unknown);
    }
    let home = &world.home;
    let own_box = path
        .strip_prefix(home.join(BOX_HOMES))
        .ok()
        .and_then(Path::to_str)
        .and_then(|name| name.strip_prefix(BOX_PREFIX))
        .filter(|name| !name.contains('/'));
    if own_box.is_none() && !element(home, path) {
        return Err(Refusal::NotAnElement);
    }
    if is_document(home, path) || holds_documents(inventory, path) {
        return Err(Refusal::Documents);
    }
    if is_protected(home, path, own_box) {
        return Err(Refusal::Protected);
    }
    if !world.complete() {
        return Err(Refusal::Unknown);
    }
    if world.holds_command(path) {
        return Err(Refusal::Command);
    }
    let taken = if let Some(name) = own_box {
        let Some(boxes) = &world.boxes else {
            return Err(Refusal::Unknown);
        };
        boxes.contains(name)
            || world.apps.iter().any(
                |app| matches!(&app.identity, Identity::AppImage { name: other } if other == name),
            )
    } else {
        Index::new(world)
            .other(disk, inventory, path, &[])
            .is_some()
    };
    if taken {
        return Err(Refusal::Shared);
    }
    if !disk.exists(path) {
        return Err(Refusal::Gone);
    }
    Ok(())
}

/// The packages `pacman.log` says were removed and are not installed now.
#[must_use]
pub fn removed_packages(log: &str, world: &World) -> Vec<String> {
    let installed = Index::new(world);
    let mut names = BTreeSet::new();
    for transaction in crate::history::read(log, usize::MAX) {
        for change in transaction.packages {
            if change.action == crate::history::Action::Removed {
                names.insert(change.name);
            }
        }
    }
    names
        .into_iter()
        .filter(|name| !installed.packages.contains_key(name.as_str()))
        .collect()
}

#[cfg(test)]
mod tests;
