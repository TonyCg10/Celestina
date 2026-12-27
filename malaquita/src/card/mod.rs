//! An application's or package's card: the origins it can be installed from with their sizes
//! and new dependencies, the Flatpak permissions, the AUR facts, or the technical card of a
//! package the catalog has no card for. Read on a worker, drawn by [`view`].

mod view;

pub use view::{barita_key, deps_key, install_key, origin_key, remove_key};

use malaquita_core::{
    alpm_read::{PackageDb, PkgInfo},
    aur::AurInfo,
    card::TechnicalCard,
    catalog::{FlatpakRef, Icon},
    flatpak::Permissions,
    leftovers::Identity,
    search::Origin,
};

use crate::{
    copy,
    leftovers::section::Created,
    source::{Library, Operate, OperateKind, Source},
    widgets::Scroller,
};

/// The most new dependencies a card names.
const MAX_NEW_DEPS: usize = 60;

/// What Calisto says about an AUR package. Another chunk reads it from `calisto-client`;
/// until then the card shows «sin consultar».
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Calisto {
    /// Nobody has reviewed this package's build files on this machine.
    Unreviewed,
    Approved {
        version: String,
    },
    /// An older version was approved; this one is new.
    Stale {
        approved: String,
    },
}

/// One origin of a card with what installing from it means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginFacts {
    pub origin: Origin,
    pub version: String,
    /// Already formatted in the unit its origin speaks (pacman binary, Flatpak decimal).
    pub download: Option<String>,
    pub installed_size: Option<String>,
    pub installed: bool,
    /// Repository packages that would enter with it.
    pub new_deps: Vec<String>,
    /// The Flatpak ref, for an origin that is one.
    pub flatpak: Option<FlatpakRef>,
    pub permissions: Option<Permissions>,
}

/// Everything a card shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// The application id, or the package name.
    pub id: String,
    pub name: String,
    pub summary: String,
    pub icon: Option<Icon>,
    /// A catalog card exists; false cards show the technical one.
    pub has_card: bool,
    /// Ordered by recommendation: the first is the one «Recomendado» marks.
    pub origins: Vec<OriginFacts>,
    pub technical: Option<TechnicalCard>,
    pub aur: Option<AurInfo>,
    pub calisto: Option<Calisto>,
    /// What of this application is installed, for the folders it has created.
    pub installed_as: Vec<Identity>,
}

/// The answer of a card worker.
#[derive(Debug)]
pub struct CardLoaded {
    pub ticket: u64,
    pub card: Option<Box<Card>>,
}

/// The name of a dependency without its version constraint (`libpulse>=16` is `libpulse`).
fn dependency_name(entry: &str) -> &str {
    entry
        .split(|c: char| ['<', '>', '=', ':'].contains(&c))
        .next()
        .unwrap_or(entry)
        .trim()
}

/// The packages `info` needs that are not installed yet.
fn new_dependencies(info: &PkgInfo, db: &dyn PackageDb) -> Vec<String> {
    info.depends
        .iter()
        .map(|entry| dependency_name(entry))
        .filter(|name| !name.is_empty())
        .filter(|name| db.info(name).is_some_and(|dep| !dep.installed))
        .take(MAX_NEW_DEPS)
        .map(str::to_owned)
        .collect()
}

fn repo_origin(repo: &str, info: &PkgInfo, db: &dyn PackageDb) -> OriginFacts {
    OriginFacts {
        origin: Origin::Repo {
            repo: repo.to_owned(),
        },
        version: info.version.clone(),
        download: (info.download_size > 0).then(|| copy::size::binary(info.download_size)),
        installed_size: (info.installed_size > 0).then(|| copy::size::binary(info.installed_size)),
        installed: info.installed,
        new_deps: new_dependencies(info, db),
        flatpak: None,
        permissions: None,
    }
}

/// Reads the card of `id`: an application of the catalog, a repository or installed
/// package, or an AUR package. Blocks.
pub fn load(source: &dyn Source, library: Option<&Library>, id: &str) -> Option<Card> {
    let db = source.db().ok()?;
    if let Some(entry) = library.and_then(|library| library.entry(id)) {
        return Some(app_card(source, entry, &*db));
    }
    if let Some(info) = db.full_info(id) {
        let repo = info.repo.clone().unwrap_or_default();
        let origin = repo_origin(&repo, &info, &*db);
        let installed_as = info
            .installed
            .then(|| package_identity(&info.name))
            .into_iter()
            .collect();
        return Some(Card {
            id: info.name.clone(),
            name: info.name.clone(),
            summary: info.description.clone(),
            icon: None,
            has_card: false,
            origins: vec![origin],
            technical: Some(TechnicalCard::from(info)),
            aur: None,
            calisto: None,
            installed_as,
        });
    }
    let info = source.aur_info(id)?;
    Some(Card {
        id: info.name.clone(),
        name: info.name.clone(),
        summary: info.description.clone(),
        icon: None,
        has_card: false,
        origins: vec![OriginFacts {
            origin: Origin::Aur,
            version: info.version.clone(),
            download: None,
            installed_size: None,
            installed: false,
            new_deps: Vec::new(),
            flatpak: None,
            permissions: None,
        }],
        technical: None,
        calisto: Some(Calisto::Unreviewed),
        installed_as: Vec::new(),
        aur: Some(info),
    })
}

fn app_card(
    source: &dyn Source,
    entry: &malaquita_core::catalog::AppEntry,
    db: &dyn PackageDb,
) -> Card {
    let mut origins = Vec::new();
    let mut installed_as = Vec::new();
    for package in &entry.packages {
        let Some(info) = db.info(package) else {
            continue;
        };
        let Some(repo) = info.repo.clone() else {
            continue;
        };
        if info.installed {
            installed_as.push(package_identity(&info.name));
        }
        origins.push(repo_origin(&repo, &info, db));
    }
    let installed_flatpaks = if entry.flatpaks.is_empty() {
        Default::default()
    } else {
        source.flatpak_installed()
    };
    for flatpak in &entry.flatpaks {
        let facts = source.flatpak_facts(flatpak);
        let installed = flatpak_app_id(&flatpak.reference).is_some_and(|id| {
            installed_flatpaks.contains(&(id.to_owned(), flatpak.installation.clone()))
        });
        if let Some(id) = flatpak_app_id(&flatpak.reference).filter(|_| installed) {
            installed_as.push(Identity::Flatpak { id: id.to_owned() });
        }
        origins.push(OriginFacts {
            origin: Origin::Flathub {
                remote: flatpak.remote.clone(),
                installation: flatpak.installation.clone(),
                reference: flatpak.reference.clone(),
            },
            version: String::new(),
            download: facts.download.map(copy::size::decimal),
            installed_size: facts.installed.map(copy::size::decimal),
            installed,
            new_deps: Vec::new(),
            flatpak: Some(flatpak.clone()),
            permissions: facts.permissions,
        });
    }
    origins.sort_by_key(|facts| origin_priority(&facts.origin));
    Card {
        id: entry.id.clone(),
        name: entry.name.clone(),
        summary: entry.summary.clone(),
        icon: entry.icon.clone(),
        has_card: true,
        origins,
        technical: None,
        aur: None,
        calisto: None,
        installed_as,
    }
}

fn package_identity(name: &str) -> Identity {
    Identity::Package {
        name: name.to_owned(),
        base: name.to_owned(),
    }
}

/// The application id of a Flatpak ref (`app/<id>/<arch>/<branch>`).
fn flatpak_app_id(reference: &str) -> Option<&str> {
    let mut parts = reference.split('/');
    (parts.next()? == "app").then_some(())?;
    parts.next().filter(|id| !id.is_empty())
}

/// How a card's page stands.
#[derive(Debug)]
pub enum Load {
    Idle,
    Loading,
    Ready(Box<Card>),
    Missing,
}

/// What a click on the card asks the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Operate(Operate),
    /// Open Barita on this application's Flatpak permissions.
    OpenBarita(String),
}

/// The page's state.
#[derive(Debug)]
pub struct CardPage {
    pub load: Load,
    pub id: String,
    /// `id` is a package name: the catalog of applications is skipped.
    pub package: bool,
    ticket: u64,
    /// The origin the selector shows; the recommended one (index 0) at first.
    pub selected: usize,
    pub deps_open: bool,
    /// What the installed application has created, once read.
    created: Option<Created>,
    scroller: Scroller,
}

impl Default for CardPage {
    fn default() -> Self {
        CardPage::new()
    }
}

impl CardPage {
    pub fn new() -> CardPage {
        CardPage {
            load: Load::Idle,
            id: String::new(),
            package: false,
            ticket: 0,
            selected: 0,
            deps_open: false,
            created: None,
            scroller: Scroller::default(),
        }
    }

    /// Starts showing `id`; the ticket the worker answers with.
    pub fn begin(&mut self, id: &str) -> u64 {
        self.ticket += 1;
        self.id = id.to_owned();
        self.load = Load::Loading;
        self.selected = 0;
        self.deps_open = false;
        self.created = None;
        self.scroller.reset();
        self.ticket
    }

    /// Asks for the same card again, without blanking it.
    pub fn reload(&mut self) -> u64 {
        self.ticket += 1;
        self.ticket
    }

    /// A worker's answer; false when it was for an older card.
    pub fn loaded(&mut self, loaded: CardLoaded) -> bool {
        if loaded.ticket != self.ticket {
            return false;
        }
        self.load = match loaded.card {
            Some(card) => Load::Ready(card),
            None => Load::Missing,
        };
        true
    }

    /// The folders of the card `ticket`.
    pub fn created(&mut self, ticket: u64, created: Created) {
        if ticket == self.ticket {
            self.created = Some(created);
        }
    }

    /// The ticket of the card being read.
    pub fn ticket(&self) -> u64 {
        self.ticket
    }

    pub fn card(&self) -> Option<&Card> {
        match &self.load {
            Load::Ready(card) => Some(card),
            _ => None,
        }
    }

    /// The facts of the origin the selector shows.
    pub fn selected_origin(&self) -> Option<&OriginFacts> {
        let card = self.card()?;
        card.origins
            .get(self.selected.min(card.origins.len().saturating_sub(1)))
    }

    /// The title of the page: the card's name once it is read.
    pub fn title(&self) -> String {
        self.card()
            .map_or_else(|| self.id.clone(), |card| card.name.clone())
    }

    /// The operation the main button of the selected origin asks for.
    pub fn operation(&self, kind: OperateKind) -> Option<Operate> {
        let card = self.card()?;
        let origin = self.selected_origin()?;
        Some(Operate {
            kind,
            id: card.id.clone(),
            name: card.name.clone(),
            origin: origin.origin.clone(),
            package: !card.has_card,
        })
    }

    pub fn tick(&mut self, cx: &mut celestina_app::TickCx<'_>) {
        self.scroller.tick(view::scroll_key(), cx);
    }
}

/// The lower the number, the earlier the card recommends the origin.
fn origin_priority(origin: &Origin) -> u8 {
    match origin {
        Origin::Repo { .. } => 0,
        Origin::Flathub { .. } => 1,
        Origin::Aur => 2,
    }
}
