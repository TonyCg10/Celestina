//! The Instalados page: repository packages, foreign (AUR) packages and Flatpak apps with
//! filters, the technical card and the removal.

pub mod plan;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::Duration,
};

use calisto_client::appimages::{AppimageItem, AppimageScanState};
use calisto_client::{Reason, X11Support};
use celestina_app::{
    controls::{icon_button, segment_key, segmented, Label},
    AppCx, MenuItem, MenuItemKind, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{row as list_row, Cut, Lead, RowSpec, Tone};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, size};
use celestina_ui::{
    view, Align, ButtonMask, Justify, Key, PointerButton, PointerPhase, PointerSpec,
};
use malaquita_core::{
    alpm_read::{AlpmDb, InstallReason, PackageDb, PkgInfo},
    appimage::is_installed,
    catalog::appstream::Icon,
    flatpak::{parse_list, InstalledApp},
    history::epoch,
    install::HelperState,
    leftovers::parse_desktop,
    search::Origin,
};

use crate::{
    copy, exec,
    rows::{origin_label, origin_tone},
    section::{Load, PageRequest, Section, SectionMessage, SectionView},
    source::{Env, Operate, OperateKind},
    widgets::{blank, chips, flat_column, helper_hint, id_of, note, plate, style, tile, Scroller},
};

/// Rows shown at first and added by each "show more" press.
const CHUNK: usize = 30;
/// A narrower list drops the chips of its rows.
const CHIPS_FROM: f32 = 560.0;
/// The room of a row's size.
const SIZE_ROOM: f32 = 76.0;

/// What the machine says is installed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledData {
    pub packages: Vec<PkgInfo>,
    /// The dependencies nothing needs (`pacman -Qdtq`).
    pub orphans: HashSet<String>,
    pub flatpaks: Vec<InstalledApp>,
    /// The icon each package's own desktop entry names, by package.
    pub icons: HashMap<String, Icon>,
}

/// Reads the real machine; blocks.
///
/// # Errors
/// Why the package database did not open.
pub fn read_system() -> Result<InstalledData, String> {
    let db = AlpmDb::open().map_err(|error| error.to_string())?;
    let packages = db.installed();
    let icons = db
        .package_apps()
        .into_iter()
        .filter_map(|apps| {
            let icon = desktop_icon(&apps.name, &apps.desktops, |path| {
                std::fs::read_to_string(Path::new("/").join(path)).ok()
            })?;
            Some((apps.name, icon))
        })
        .collect();
    let orphans = exec::which("pacman")
        .and_then(|pacman| {
            exec::capture(&pacman, &["-Qdtq"], Duration::from_secs(20), 1 << 20).ok()
        })
        .map(|got| got.stdout.lines().map(str::to_owned).collect())
        .unwrap_or_default();
    let flatpaks = exec::which("flatpak")
        .and_then(|flatpak| {
            exec::capture(
                &flatpak,
                &[
                    "list",
                    "--app",
                    "--columns=application,name,version,origin,installation",
                ],
                Duration::from_secs(20),
                1 << 20,
            )
            .ok()
        })
        .map(|got| parse_list(&got.stdout))
        .unwrap_or_default();
    Ok(InstalledData {
        packages,
        orphans,
        flatpaks,
        icons,
    })
}

/// The icon of `package`: from the desktop entry called like it, else from the
/// first of its entries that names one.
fn desktop_icon(
    package: &str,
    desktops: &[String],
    read: impl Fn(&str) -> Option<String>,
) -> Option<Icon> {
    let id = |path: &str| {
        let file = path.rsplit('/').next().unwrap_or(path);
        file.strip_suffix(".desktop").unwrap_or(file).to_owned()
    };
    let own = desktops.iter().filter(|path| id(path) == package);
    let others = desktops.iter().filter(|path| id(path) != package);
    own.chain(others).find_map(|path| {
        let name = parse_desktop(&id(path), &read(path)?).icon?;
        Some(if name.starts_with('/') {
            Icon::File(name.into())
        } else {
            Icon::Stock(name)
        })
    })
}

/// A worker's answer.
#[derive(Debug)]
pub enum Msg {
    Loaded(Result<InstalledData, String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKind {
    Repo(String),
    Aur,
    Flatpak {
        remote: String,
        installation: String,
    },
    Appimage {
        review: bool,
        detected: bool,
    },
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The package name, or the application id.
    pub id: String,
    pub name: String,
    pub version: String,
    pub summary: String,
    pub kind: RowKind,
    pub size: u64,
    pub explicit: bool,
    pub orphan: bool,
    pub installed_at: i64,
    pub icon: Option<Icon>,
}

impl Row {
    /// Where a package or a Flatpak app comes from; none for an `AppImage`.
    pub fn origin(&self) -> Option<Origin> {
        Some(match &self.kind {
            RowKind::Repo(repo) => Origin::Repo { repo: repo.clone() },
            RowKind::Aur => Origin::Aur,
            RowKind::Flatpak {
                remote,
                installation,
            } => Origin::Flathub {
                remote: remote.clone(),
                installation: installation.clone(),
                reference: self.id.clone(),
            },
            RowKind::Appimage { .. } => return None,
        })
    }

    /// What the row's trash button asks for.
    fn remove_request(&self) -> PageRequest {
        match self.origin() {
            Some(origin) => PageRequest::Remove(Operate {
                kind: OperateKind::Remove,
                id: self.id.clone(),
                name: self.name.clone(),
                origin,
                package: !matches!(self.kind, RowKind::Flatpak { .. }),
            }),
            None => PageRequest::RemoveAppimage(self.id.clone()),
        }
    }

    /// Whether removing it needs the package helper.
    fn needs_helper(&self) -> bool {
        matches!(self.kind, RowKind::Repo(_) | RowKind::Aur)
    }
}

fn failed_installs(items: &[AppimageItem]) -> Vec<(String, String, Reason)> {
    items
        .iter()
        .filter(|item| !is_installed(item) && item.job.is_none())
        .filter_map(|item| {
            let failure = item.last_failure.as_ref()?;
            Some((item.key.clone(), item.name.clone(), failure.reason.clone()))
        })
        .collect()
}

/// The lines of Calisto's `AppImage` area.
pub fn appimage_rows(items: &[AppimageItem], x11: X11Support) -> Vec<Row> {
    items
        .iter()
        .filter(|item| is_installed(item))
        .map(|item| Row {
            id: item.key.clone(),
            name: item.name.clone(),
            version: item.version.clone().unwrap_or_default(),
            summary: item.last_failure.as_ref().map_or_else(
                || copy::appimage::ROW_SUMMARY.to_owned(),
                |failure| copy::appimage::past_refusal(&failure.reason, x11),
            ),
            kind: RowKind::Appimage {
                review: item.review.is_some(),
                detected: item.scan.state == AppimageScanState::Detected,
            },
            size: item.file_bytes.saturating_add(item.tree_bytes),
            explicit: true,
            orphan: false,
            installed_at: item
                .installed_at
                .as_deref()
                .and_then(|at| epoch(&at.replace('Z', "+0000")))
                .unwrap_or(0),
            icon: None,
        })
        .collect()
}

/// The lines of `data`.
pub fn rows_of(data: &InstalledData) -> Vec<Row> {
    let mut rows: Vec<Row> = data
        .packages
        .iter()
        .map(|info| Row {
            id: info.name.clone(),
            name: info.name.clone(),
            version: info.version.clone(),
            summary: info.description.clone(),
            kind: info.repo.clone().map_or(RowKind::Aur, RowKind::Repo),
            size: info.installed_size,
            explicit: info.reason != Some(InstallReason::Dependency),
            orphan: data.orphans.contains(&info.name),
            installed_at: info.install_date.unwrap_or(0),
            icon: data.icons.get(&info.name).cloned(),
        })
        .collect();
    rows.extend(data.flatpaks.iter().map(|app| Row {
        id: app.id.clone(),
        name: if app.name.is_empty() {
            app.id.clone()
        } else {
            app.name.clone()
        },
        version: app.version.clone(),
        summary: app.id.clone(),
        kind: RowKind::Flatpak {
            remote: app.origin.clone(),
            installation: app.installation.clone(),
        },
        size: 0,
        explicit: true,
        orphan: false,
        installed_at: 0,
        // A Flatpak exports its icon to the theme under its application id.
        icon: Some(Icon::Stock(app.id.clone())),
    }));
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginFilter {
    All,
    Repo,
    Aur,
    Flatpak,
    Appimage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindFilter {
    Explicit,
    Dependency,
    Orphan,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Size,
    Date,
    Name,
}

impl OriginFilter {
    fn keeps(self, kind: &RowKind) -> bool {
        match self {
            OriginFilter::All => true,
            OriginFilter::Repo => matches!(kind, RowKind::Repo(_)),
            OriginFilter::Aur => *kind == RowKind::Aur,
            OriginFilter::Flatpak => matches!(kind, RowKind::Flatpak { .. }),
            OriginFilter::Appimage => matches!(kind, RowKind::Appimage { .. }),
        }
    }
}

const ORIGINS: [OriginFilter; 5] = [
    OriginFilter::All,
    OriginFilter::Repo,
    OriginFilter::Aur,
    OriginFilter::Flatpak,
    OriginFilter::Appimage,
];
const KINDS: [KindFilter; 4] = [
    KindFilter::Explicit,
    KindFilter::Dependency,
    KindFilter::Orphan,
    KindFilter::All,
];
const SORTS: [Sort; 3] = [Sort::Size, Sort::Date, Sort::Name];

fn origin_key() -> Key {
    Key::named("malaquita-installed-origin")
}
fn kind_key() -> Key {
    Key::named("malaquita-installed-kind")
}
fn sort_key() -> Key {
    Key::named("malaquita-installed-sort")
}
pub fn appimage_button_key() -> Key {
    Key::named("malaquita-installed-appimage")
}
pub fn dismiss_key(index: usize) -> Key {
    Key::indexed("malaquita-installed-dismiss", index as u64)
}
fn more_key() -> Key {
    Key::named("malaquita-installed-more")
}
fn scroll_key() -> Key {
    Key::named("malaquita-installed-scroll")
}
pub fn open_key(index: usize) -> Key {
    Key::indexed("malaquita-installed-open", index as u64)
}
pub fn remove_key(index: usize) -> Key {
    Key::indexed("malaquita-installed-remove", index as u64)
}
/// The area of a row that takes the right click: its menu hangs there.
pub fn menu_key(index: usize) -> Key {
    Key::indexed("malaquita-installed-menu", index as u64)
}

/// The page.
pub struct Installed {
    env: Env,
    load: Load<Vec<Row>>,
    /// Calisto's rows, read again when its areas change.
    appimages: Vec<Row>,
    /// First installs that failed: name, shown name and why. Not installed programs.
    failed: Vec<(String, String, Reason)>,
    origin: OriginFilter,
    kind: KindFilter,
    sort: Sort,
    shown: usize,
    helper: Option<HelperState>,
    requests: Vec<PageRequest>,
    scroller: Scroller,
    /// The open row menu: its anchor and the id and kind of its row, held at
    /// the right press since a reload or a new order shifts the rows.
    opened: Option<(Key, String, RowKind)>,
}

/// The page of this section.
pub fn page(env: &Env) -> Box<dyn SectionView> {
    Box::new(Installed::new(env.clone()))
}

impl Installed {
    pub fn new(env: Env) -> Installed {
        let items = env.calisto.appimages();
        Installed {
            appimages: appimage_rows(&items, env.calisto.x11_support()),
            failed: failed_installs(&items),
            env,
            load: Load::Idle,
            origin: OriginFilter::All,
            kind: KindFilter::Explicit,
            sort: Sort::Size,
            shown: CHUNK,
            helper: None,
            requests: Vec::new(),
            scroller: Scroller::default(),
            opened: None,
        }
    }

    fn start(&mut self) {
        self.load = Load::Loading;
        let source = std::sync::Arc::clone(&self.env.source);
        if let Err(error) = self.env.workers.spawn(
            move || Msg::Loaded(source.installed()),
            |msg| crate::app::Message::Section(SectionMessage::Installed(msg)),
        ) {
            eprintln!("malaquita: no thread for the installed list: {error}");
        }
    }

    /// The data a worker read.
    pub fn loaded(&mut self, result: Result<InstalledData, String>) {
        self.load = match result {
            Ok(data) => Load::Ready(rows_of(&data)),
            Err(error) => {
                eprintln!("malaquita: the installed list did not load: {error}");
                Load::Failed
            }
        };
    }

    /// What the machine says is installed, then Calisto's `AppImage` rows.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.load
            .ready()
            .into_iter()
            .flatten()
            .chain(&self.appimages)
    }

    pub fn set_filters(&mut self, origin: OriginFilter, kind: KindFilter, sort: Sort) {
        self.origin = origin;
        self.kind = kind;
        self.sort = sort;
        self.shown = CHUNK;
    }

    /// The rows the filters keep, in the chosen order.
    pub fn visible(&self) -> Vec<&Row> {
        let mut rows: Vec<&Row> = self
            .rows()
            .filter(|row| self.origin.keeps(&row.kind))
            .filter(|row| match self.kind {
                KindFilter::All => true,
                KindFilter::Explicit => row.explicit,
                KindFilter::Dependency => !row.explicit && !row.orphan,
                KindFilter::Orphan => row.orphan,
            })
            .collect();
        match self.sort {
            Sort::Size => {
                rows.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)))
            }
            Sort::Date => rows.sort_by(|a, b| {
                b.installed_at
                    .cmp(&a.installed_at)
                    .then_with(|| a.name.cmp(&b.name))
            }),
            Sort::Name => rows.sort_by_key(|row| row.name.to_lowercase()),
        }
        rows
    }

    fn blocked(&self) -> Option<&HelperState> {
        self.helper
            .as_ref()
            .filter(|state| **state != HelperState::Ready)
    }

    fn counts(&self) -> ([usize; 5], [usize; 4]) {
        let rows: Vec<&Row> = self.rows().collect();
        let by_origin =
            |filter: OriginFilter| rows.iter().filter(|row| filter.keeps(&row.kind)).count();
        let by_kind = |filter: KindFilter| {
            rows.iter()
                .filter(|row| match filter {
                    KindFilter::All => true,
                    KindFilter::Explicit => row.explicit,
                    KindFilter::Dependency => !row.explicit && !row.orphan,
                    KindFilter::Orphan => row.orphan,
                })
                .count()
        };
        (ORIGINS.map(by_origin), KINDS.map(by_kind))
    }

    fn row_view(&self, index: usize, row: &Row, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let seed = id_of(&format!("installed-{index}"));
        let mut items = match row.origin() {
            Some(origin) => vec![(origin_label(&origin), origin_tone(&origin))],
            None => vec![(copy::appimage::LABEL.to_owned(), Tone::Plain)],
        };
        if let RowKind::Appimage { review, detected } = row.kind {
            if review {
                items.push((copy::appimage::REVIEW_CHIP.to_owned(), Tone::Warn));
            }
            if detected {
                items.push((copy::appimage::DETECTED_CHIP.to_owned(), Tone::Warn));
            }
        }
        if row.orphan {
            items.push((copy::installed::ORPHAN.to_owned(), Tone::Warn));
        }
        let line = format!("{}  {}", row.name, row.version);
        let summary = if row.summary.is_empty() {
            copy::search::PACKAGE_FALLBACK
        } else {
            &row.summary
        };
        let glyph = if matches!(row.kind, RowKind::Flatpak { .. } | RowKind::Appimage { .. }) {
            "app-window"
        } else {
            "package"
        };
        let spec = RowSpec {
            lead: Lead::View(tile(
                Key::indexed("malaquita-installed-tile", seed),
                row.icon.as_ref(),
                glyph,
                size::GLYPH_TILE,
            )),
            title: &line,
            detail: Some(summary),
            detail_cut: Cut::End,
            selected: false,
            enabled: true,
            trailing: Vec::new(),
        };
        let open = list_row(open_key(index), spec, cx)
            .grow()
            .min_width(0.0)
            .label(row.name.clone());
        let size_text = if row.size == 0 {
            copy::card::UNKNOWN.to_owned()
        } else {
            copy::size::binary(row.size)
        };
        let menu = PointerSpec {
            buttons: ButtonMask::RIGHT,
            ..PointerSpec::default()
        };
        let mut line_view = view::pointer_area(menu_key(index), menu)
            .width(width)
            .height(theme.metrics.large_row)
            .gap(theme.spacing.sm)
            .align(Align::Center)
            .child(open);
        if width >= CHIPS_FROM {
            let chips = chips("malaquita-installed-chips", seed, &items, cx);
            line_view = line_view.child(chips.shrink(0.0));
        }
        let blocked = self.blocked().is_some() && row.needs_helper();
        line_view
            .child(
                view::text(
                    Key::indexed("malaquita-installed-size", seed),
                    &size_text,
                    style(
                        theme.type_scale.row_secondary,
                        Weight::Regular,
                        true,
                        Role::TextLo,
                    ),
                )
                .width(SIZE_ROOM)
                .shrink(0.0),
            )
            .child(
                icon_button(
                    remove_key(index),
                    "user-trash",
                    Label::owned(copy::installed::remove_label(&row.name)),
                    !blocked,
                    cx,
                )
                .size(control::ICON_BUTTON_SIZE, control::ICON_BUTTON_SIZE)
                .shrink(0.0),
            )
    }

    /// The row at `index` of the list on screen.
    fn row_at(&self, index: usize) -> Option<&Row> {
        self.visible().into_iter().take(self.shown).nth(index)
    }

    fn open_request(row: &Row) -> PageRequest {
        match row.kind {
            RowKind::Appimage { .. } => PageRequest::OpenAppimage(row.id.clone()),
            RowKind::Flatpak { .. } => PageRequest::OpenCard(row.id.clone()),
            _ => PageRequest::OpenPackage(row.id.clone()),
        }
    }

    /// The items of a right click on `anchor`, holding its row for the pick;
    /// `None` when no shown row has that anchor.
    pub fn open_menu(&mut self, anchor: Key) -> Option<Vec<MenuItem>> {
        let at = (0..self.shown).find(|at| menu_key(*at) == anchor)?;
        let row = self.row_at(at)?;
        self.opened = Some((anchor, row.id.clone(), row.kind.clone()));
        Some(self.menu(at))
    }

    /// The row's two actions, as its right click offers them.
    pub fn menu(&self, index: usize) -> Vec<MenuItem> {
        let Some(row) = self.row_at(index) else {
            return Vec::new();
        };
        let blocked = self.blocked().is_some() && row.needs_helper();
        let item = |label: &str, enabled| MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Action,
            enabled,
            ..MenuItem::default()
        };
        vec![
            item(copy::installed::OPEN_CARD, true),
            item(copy::dialog::REMOVE, !blocked),
        ]
    }
}

impl SectionView for Installed {
    fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        match &self.load {
            Load::Idle | Load::Loading => {
                return blank(
                    "malaquita-installed-loading",
                    "package",
                    true,
                    copy::installed::LOADING_TITLE,
                    copy::installed::LOADING_TEXT,
                    None,
                    cx,
                )
            }
            Load::Failed => {
                return blank(
                    "malaquita-installed-failed",
                    "circle-alert",
                    false,
                    copy::installed::FAILED_TITLE,
                    copy::installed::FAILED_TEXT,
                    None,
                    cx,
                )
            }
            Load::Ready(_) => {}
        }
        let width = area.0;
        let (by_origin, by_kind) = self.counts();
        let origin_labels: Vec<String> = ORIGINS
            .iter()
            .zip(by_origin)
            .map(|(filter, count)| copy::installed::origin_filter(*filter as usize, count))
            .collect();
        let kind_labels: Vec<String> = KINDS
            .iter()
            .zip(by_kind)
            .map(|(filter, count)| copy::installed::kind_filter(*filter as usize, count))
            .collect();
        let origin_refs: Vec<&str> = origin_labels.iter().map(String::as_str).collect();
        let kind_refs: Vec<&str> = kind_labels.iter().map(String::as_str).collect();
        let mut content = flat_column(Key::named("malaquita-installed-col"), width, theme);
        if let Some(state) = self.blocked() {
            content = content.children(helper_hint(state, width, cx));
        }
        if let Some(why) = crate::appimage::unavailable(&*self.env.calisto) {
            content = content.child(note(
                Key::named("malaquita-installed-calisto"),
                "circle-alert",
                why,
                width,
                cx,
            ));
        }
        for (at, (_, name, why)) in self.failed.iter().enumerate() {
            content = content
                .child(note(
                    Key::indexed("malaquita-installed-failed-install", at as u64),
                    "circle-alert",
                    &copy::appimage::not_installed(
                        name,
                        &copy::appimage::past_refusal(why, self.env.calisto.x11_support()),
                    ),
                    width,
                    cx,
                ))
                .child(
                    view::row(Key::indexed("malaquita-installed-dismiss-row", at as u64))
                        .justify(Justify::End)
                        .child(celestina_app::controls::button(
                            dismiss_key(at),
                            copy::appimage::CLOSE,
                            celestina_app::controls::ButtonKind::Cancel,
                            true,
                            cx,
                        )),
                );
        }
        content = content.child(
            view::row(Key::named("malaquita-installed-actions"))
                .justify(Justify::End)
                .child(celestina_app::controls::button(
                    appimage_button_key(),
                    copy::appimage::BUTTON,
                    celestina_app::controls::ButtonKind::Normal,
                    true,
                    cx,
                )),
        );
        content = content
            .child(segmented(
                origin_key(),
                &origin_refs,
                self.origin as usize,
                cx,
            ))
            .child(
                view::row(Key::named("malaquita-installed-filters"))
                    .gap(theme.spacing.md)
                    .align(Align::Center)
                    .wrap_items()
                    .child(segmented(kind_key(), &kind_refs, self.kind as usize, cx))
                    .child(segmented(
                        sort_key(),
                        &copy::installed::SORTS,
                        self.sort as usize,
                        cx,
                    )),
            );
        let visible = self.visible();
        if visible.is_empty() {
            let (title, text) = if self.kind == KindFilter::Orphan {
                (
                    copy::installed::NO_ORPHANS_TITLE,
                    copy::installed::NO_ORPHANS_TEXT,
                )
            } else {
                (
                    copy::installed::NOTHING_TITLE,
                    copy::installed::NOTHING_TEXT,
                )
            };
            content = content.child(blank(
                "malaquita-installed-empty",
                "check",
                false,
                title,
                text,
                None,
                cx,
            ));
        } else {
            let inner = width - 2.0 * theme.metrics.plate_padding;
            let take = self.shown.min(visible.len());
            let mut children: Vec<View> = visible[..take]
                .iter()
                .enumerate()
                .map(|(at, row)| self.row_view(at, row, inner, cx))
                .collect();
            if visible.len() > take {
                let more = (visible.len() - take).min(CHUNK);
                children.push(celestina_app::controls::button(
                    more_key(),
                    &copy::installed::show_more(more, visible.len() - take),
                    celestina_app::controls::ButtonKind::Cancel,
                    true,
                    cx,
                ));
            }
            content = content.child(plate(
                Key::named("malaquita-installed-card"),
                children,
                width,
                cx,
            ));
        }
        if self.kind == KindFilter::Dependency {
            content = content.child(note(
                Key::named("malaquita-installed-note"),
                "info",
                copy::installed::DEPENDENCY_NOTE,
                width,
                cx,
            ));
        }
        self.scroller.view(scroll_key(), content, area.1)
    }

    fn event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::Pointer(key, press)
                if press.phase == PointerPhase::Press
                    && press.button == Some(PointerButton::Right) =>
            {
                let Some(items) = self.open_menu(*key) else {
                    return false;
                };
                cx.open_menu_at_pointer(*key, items);
                true
            }
            UiEvent::Scroll(..) => self.scroller.event(ev),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let key = *key;
                for (at, filter) in ORIGINS.iter().enumerate() {
                    if key == segment_key(&origin_key(), at) {
                        self.set_filters(*filter, self.kind, self.sort);
                        return true;
                    }
                }
                for (at, filter) in KINDS.iter().enumerate() {
                    if key == segment_key(&kind_key(), at) {
                        self.set_filters(self.origin, *filter, self.sort);
                        return true;
                    }
                }
                for (at, sort) in SORTS.iter().enumerate() {
                    if key == segment_key(&sort_key(), at) {
                        self.set_filters(self.origin, self.kind, *sort);
                        return true;
                    }
                }
                if key == appimage_button_key() {
                    self.requests.push(PageRequest::ChooseAppimage);
                    return true;
                }
                if let Some((_, (name, ..))) = self
                    .failed
                    .iter()
                    .enumerate()
                    .find(|(at, _)| key == dismiss_key(*at))
                {
                    self.requests
                        .push(PageRequest::DismissAppimage(name.clone()));
                    return true;
                }
                if key == more_key() {
                    self.shown += CHUNK;
                    return true;
                }
                let target = self
                    .visible()
                    .into_iter()
                    .take(self.shown)
                    .enumerate()
                    .find_map(|(at, row)| {
                        if key == open_key(at) {
                            Some(Self::open_request(row))
                        } else if key == remove_key(at) {
                            Some(row.remove_request())
                        } else {
                            None
                        }
                    });
                match target {
                    Some(request) => {
                        self.requests.push(request);
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        }
    }

    fn message(&mut self, msg: SectionMessage, _cx: &mut AppCx<'_>) {
        if let SectionMessage::Installed(Msg::Loaded(result)) = msg {
            self.loaded(result);
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize) -> bool {
        let Some((at, id, kind)) = self.opened.take() else {
            return false;
        };
        let Some(row) = self
            .rows()
            .find(|row| at == anchor && row.id == id && row.kind == kind)
        else {
            return false;
        };
        let request = match index {
            0 => Self::open_request(row),
            _ => row.remove_request(),
        };
        self.requests.push(request);
        true
    }

    fn shown(&mut self) {
        if matches!(self.load, Load::Idle) {
            self.start();
        }
    }

    fn calisto_changed(&mut self) {
        let items = self.env.calisto.appimages();
        self.appimages = appimage_rows(&items, self.env.calisto.x11_support());
        self.failed = failed_installs(&items);
    }

    fn invalidate(&mut self) {
        self.calisto_changed();
        if !matches!(self.load, Load::Loading) {
            self.load = Load::Idle;
        }
    }

    fn set_helper(&mut self, state: &HelperState) {
        self.helper = Some(state.clone());
    }

    fn take_requests(&mut self) -> Vec<PageRequest> {
        std::mem::take(&mut self.requests)
    }

    fn status(&self) -> Option<String> {
        let rows = self.load.ready()?;
        let flatpaks = rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Flatpak { .. }))
            .count();
        Some(copy::installed::status(
            rows.len() - flatpaks,
            flatpaks,
            self.appimages.len(),
        ))
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }
}

#[allow(dead_code)]
const _SECTION: Section = Section::Installed;

#[cfg(test)]
mod icon_tests {
    use super::*;

    #[test]
    fn a_package_shows_the_icon_of_its_own_desktop_entry() {
        let desktops = vec!["a/extra.desktop".to_owned(), "a/gimp.desktop".to_owned()];
        let read = |path: &str| {
            let icon = if path.ends_with("gimp.desktop") {
                "gimp"
            } else {
                "/opt/x.png"
            };
            Some(format!("[Desktop Entry]\nIcon={icon}\n"))
        };
        assert_eq!(
            desktop_icon("gimp", &desktops, read),
            Some(Icon::Stock("gimp".to_owned()))
        );
        assert_eq!(
            desktop_icon("other", &desktops, read),
            Some(Icon::File("/opt/x.png".into()))
        );
        assert_eq!(desktop_icon("gimp", &[], read), None);
    }
}
