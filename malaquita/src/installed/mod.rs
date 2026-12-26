//! The Instalados page: repository packages, foreign (AUR) packages and Flatpak apps with
//! filters, the technical card and the removal.

pub mod plan;

use std::{collections::HashSet, time::Duration};

use celestina_app::{
    controls::{card, icon_button, segment_key, segmented, Label},
    table::cut_to_width,
    AppCx, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon, size, spacing};
use celestina_ui::{view, Key, Plate};
use malaquita_core::{
    alpm_read::{AlpmDb, InstallReason, PackageDb, PkgInfo},
    flatpak::{parse_list, InstalledApp},
    install::HelperState,
    search::Origin,
};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy, exec,
    rows::{origin_label, origin_role},
    section::{Load, PageRequest, Section, SectionMessage, SectionView},
    source::{Env, Operate, OperateKind},
    widgets::{
        chip_width, chips, helper_hint, id_of, label, note_height, style, tile, Scroller, Stack,
        LABEL_HEIGHT, TALL_ROW,
    },
};

/// Rows shown at first and added by each "show more" press.
const CHUNK: usize = 30;

/// What the machine says is installed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledData {
    pub packages: Vec<PkgInfo>,
    /// The dependencies nothing needs (`pacman -Qdtq`).
    pub orphans: HashSet<String>,
    pub flatpaks: Vec<InstalledApp>,
}

/// Reads the real machine; blocks.
///
/// # Errors
/// Why the package database did not open.
pub fn read_system() -> Result<InstalledData, String> {
    let db = AlpmDb::open().map_err(|error| error.to_string())?;
    let packages = db.installed();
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
}

impl Row {
    pub fn origin(&self) -> Origin {
        match &self.kind {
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
        }
    }

    fn remove(&self) -> Operate {
        Operate {
            kind: OperateKind::Remove,
            id: self.id.clone(),
            name: self.name.clone(),
            origin: self.origin(),
            package: !matches!(self.kind, RowKind::Flatpak { .. }),
        }
    }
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
    }));
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginFilter {
    All,
    Repo,
    Aur,
    Flatpak,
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

const ORIGINS: [OriginFilter; 4] = [
    OriginFilter::All,
    OriginFilter::Repo,
    OriginFilter::Aur,
    OriginFilter::Flatpak,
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

/// The page.
pub struct Installed {
    env: Env,
    load: Load<Vec<Row>>,
    origin: OriginFilter,
    kind: KindFilter,
    sort: Sort,
    shown: usize,
    helper: Option<HelperState>,
    requests: Vec<PageRequest>,
    scroller: Scroller,
}

/// The page of this section.
pub fn page(env: &Env) -> Box<dyn SectionView> {
    Box::new(Installed::new(env.clone()))
}

impl Installed {
    pub fn new(env: Env) -> Installed {
        Installed {
            env,
            load: Load::Idle,
            origin: OriginFilter::All,
            kind: KindFilter::Explicit,
            sort: Sort::Size,
            shown: CHUNK,
            helper: None,
            requests: Vec::new(),
            scroller: Scroller::default(),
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

    pub fn rows(&self) -> &[Row] {
        self.load.ready().map_or(&[], Vec::as_slice)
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
            .iter()
            .filter(|row| match self.origin {
                OriginFilter::All => true,
                OriginFilter::Repo => matches!(row.kind, RowKind::Repo(_)),
                OriginFilter::Aur => row.kind == RowKind::Aur,
                OriginFilter::Flatpak => matches!(row.kind, RowKind::Flatpak { .. }),
            })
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

    fn counts(&self) -> ([usize; 4], [usize; 4]) {
        let rows = self.rows();
        let by_origin = |filter: OriginFilter| {
            rows.iter()
                .filter(|row| match filter {
                    OriginFilter::All => true,
                    OriginFilter::Repo => matches!(row.kind, RowKind::Repo(_)),
                    OriginFilter::Aur => row.kind == RowKind::Aur,
                    OriginFilter::Flatpak => matches!(row.kind, RowKind::Flatpak { .. }),
                })
                .count()
        };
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
        let side = size::GLYPH_TILE;
        let mut items = vec![(origin_label(&row.origin()), origin_role(&row.origin()))];
        if row.orphan {
            items.push((copy::installed::ORPHAN.to_owned(), Role::Warning));
        }
        let chip_room: f32 = items
            .iter()
            .map(|(t, _)| chip_width(t, theme) + spacing::XS)
            .sum();
        let size_room = 76.0;
        let trash = control::ICON_BUTTON_SIZE;
        let fixed = 2.0 * spacing::SM + side + 2.0 * spacing::MD + size_room + trash;
        let show_chips = width - fixed > chip_room + 160.0;
        let text_room = (width - fixed - if show_chips { chip_room } else { 0.0 }).max(0.0);
        let first = style(
            theme.type_scale.row_title,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let second = style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let line = format!("{}  {}", row.name, row.version);
        let summary = if row.summary.is_empty() {
            copy::search::PACKAGE_FALLBACK
        } else {
            &row.summary
        };
        let glyph = if matches!(row.kind, RowKind::Flatpak { .. }) {
            "app-window"
        } else {
            "package"
        };
        let text = view::col(Key::indexed("malaquita-installed-text", seed))
            .width(text_room)
            .clip()
            .child(view::text(
                Key::indexed("malaquita-installed-name", seed),
                &cut_to_width(&line, first.size, text_room),
                first,
            ))
            .child(view::text(
                Key::indexed("malaquita-installed-summary", seed),
                &cut_to_width(summary, second.size, text_room),
                second,
            ));
        let mut open = view::row(open_key(index))
            .grow()
            .height(TALL_ROW)
            .radius(theme.radius_md)
            .gap(spacing::MD)
            .clip()
            .plate(Plate::Row)
            .interactive()
            .focusable()
            .label(row.name.clone())
            .child(tile(
                Key::indexed("malaquita-installed-tile", seed),
                None,
                glyph,
                side,
            ))
            .child(text);
        open.style.align_items = AlignItems::CENTER;
        open.style.padding.left = LengthPercentage::length(spacing::SM);
        let size_text = if row.size == 0 {
            copy::card::UNKNOWN.to_owned()
        } else {
            copy::size::binary(row.size)
        };
        let mut line_view = view::row(Key::indexed("malaquita-installed-row", seed))
            .width(width)
            .height(TALL_ROW)
            .gap(spacing::SM)
            .child(open);
        if show_chips {
            line_view = line_view.child(chips("malaquita-installed-chips", seed, &items, theme));
        }
        let blocked = self.blocked().is_some() && !matches!(row.kind, RowKind::Flatpak { .. });
        line_view = line_view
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
                .width(size_room),
            )
            .child(icon_button(
                remove_key(index),
                "user-trash",
                Label::owned(copy::installed::remove_label(&row.name)),
                !blocked,
                cx,
            ));
        line_view.style.align_items = AlignItems::CENTER;
        line_view
    }
}

impl SectionView for Installed {
    fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let blank = |emblem, title: &str, text: &str, prefix| {
            crate::widgets::blank(prefix, emblem, title, text, Vec::new(), area, theme)
        };
        let rows = match &self.load {
            Load::Idle | Load::Loading => {
                return blank(
                    "loader-circle",
                    copy::installed::LOADING_TITLE,
                    copy::installed::LOADING_TEXT,
                    "malaquita-installed-loading",
                )
            }
            Load::Failed => {
                return blank(
                    "circle-alert",
                    copy::installed::FAILED_TITLE,
                    copy::installed::FAILED_TEXT,
                    "malaquita-installed-failed",
                )
            }
            Load::Ready(rows) => rows,
        };
        let _ = rows;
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
        let mut stack = Stack::new(Key::named("malaquita-installed-col"), width);
        if let Some(state) = self.blocked() {
            if let Some((hint, height)) = helper_hint(state, width, theme) {
                stack.push(hint, height);
            }
        }
        stack.push(
            segmented(origin_key(), &origin_refs, self.origin as usize, cx),
            control::SEGMENT_HEIGHT,
        );
        let mut second = view::row(Key::named("malaquita-installed-filters")).gap(spacing::MD);
        second.style.align_items = AlignItems::CENTER;
        second = second
            .child(segmented(kind_key(), &kind_refs, self.kind as usize, cx))
            .child(segmented(
                sort_key(),
                &copy::installed::SORTS,
                self.sort as usize,
                cx,
            ));
        stack.push(second, control::SEGMENT_HEIGHT);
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
            stack.push(
                crate::widgets::blank(
                    "malaquita-installed-empty",
                    "check",
                    title,
                    text,
                    Vec::new(),
                    (area.0, 240.0),
                    theme,
                ),
                240.0,
            );
        } else {
            let inner = width - 2.0 * spacing::CARD_INSET;
            let take = self.shown.min(visible.len());
            let mut children: Vec<View> = visible[..take]
                .iter()
                .enumerate()
                .map(|(at, row)| self.row_view(at, row, inner, cx))
                .collect();
            let mut height = take as f32 * TALL_ROW + 2.0 * spacing::CARD_INSET;
            if visible.len() > take {
                let more = (visible.len() - take).min(CHUNK);
                children.push(celestina_app::controls::button(
                    more_key(),
                    &copy::installed::show_more(more, visible.len() - take),
                    celestina_app::controls::ButtonKind::Cancel,
                    true,
                    cx,
                ));
                height += control::CAPSULE_BUTTON_HEIGHT;
            }
            stack.push(
                card(Key::named("malaquita-installed-card"), children, cx).width(width),
                height,
            );
        }
        if self.kind == KindFilter::Dependency {
            stack.push(
                crate::widgets::hint(
                    Key::named("malaquita-installed-note"),
                    "info",
                    copy::installed::DEPENDENCY_NOTE,
                    width,
                    theme,
                ),
                note_height(copy::installed::DEPENDENCY_NOTE, width, theme),
            );
        }
        let _ = (LABEL_HEIGHT, label, icon::SM);
        let (content, total) = stack.finish();
        self.scroller.view(scroll_key(), content, total, area.1)
    }

    fn event(&mut self, ev: &UiEvent, _cx: &mut AppCx<'_>) -> bool {
        match ev {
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
                            Some(match row.kind {
                                RowKind::Flatpak { .. } => PageRequest::OpenCard(row.id.clone()),
                                _ => PageRequest::OpenPackage(row.id.clone()),
                            })
                        } else if key == remove_key(at) {
                            Some(PageRequest::Remove(row.remove()))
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

    fn shown(&mut self) {
        if matches!(self.load, Load::Idle) {
            self.start();
        }
    }

    fn invalidate(&mut self) {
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
        Some(copy::installed::status(rows.len() - flatpaks, flatpaks))
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }
}

#[allow(dead_code)]
const _SECTION: Section = Section::Installed;
