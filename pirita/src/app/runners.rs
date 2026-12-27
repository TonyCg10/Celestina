//! The runners page and its downloads: the catalogue's releases, their rows, the
//! question before a deletion and the workers. The disk work is `pirita_io::runners`.

use celestina_app::controls::RowState;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

use celestina_app::{
    controls::{
        button, button_with_icon, card, icon_button, row, section, select, tall_row, ButtonKind,
        Label,
    },
    AppCx, ViewCx,
};
use celestina_app_pieces::{cancel_key, confirm, confirm_key, Confirm};
use celestina_core::CancellationToken;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};
use pirita_core::{
    catalogue::{self, Family, Kind, Offer, Release, Runner, RunnerSource, Source, MAX_JSON_BYTES},
    BaseSettings, Program, RunnerId,
};

use super::{ui, Message, Pirita};
use crate::copy;
use pirita_io::{
    download,
    library::{Library, RunnerInfo},
    paths::Dirs,
    runners::{
        affected, can_delete, component_usage, copy_steam, delete_runner, find, install_dir,
        install_release, removable, replace_and_delete, update_runner, usage_of, utc_stamp,
        DeleteError, Failure, Installed,
    },
    tools,
};

/// Releases shown per source under DISPONIBLES.
pub const SHOWN_PER_SOURCE: usize = 5;

/// One release being downloaded, or that failed.
#[derive(Clone, Debug)]
pub struct Download {
    pub source: String,
    pub tag: String,
    pub done: u64,
    pub total: u64,
    pub failed: Option<Failure>,
    pub cancel: CancellationToken,
    /// Switch the programs of this offer when the download ends.
    pub then: Option<Offer>,
}

/// What the page knows of the catalogue.
#[derive(Debug, Default)]
pub struct Catalog {
    pub sources: Vec<Source>,
    /// By source name, newest first.
    pub releases: BTreeMap<String, Vec<Release>>,
    pub fetching: bool,
    pub fetched: bool,
    pub downloads: Vec<Download>,
    pub offers: Vec<(Offer, String)>,
    pub dismissed: BTreeSet<String>,
    pub installed: Vec<Installed>,
    /// What the question before a deletion is about, while it is open.
    pub doomed: Option<Doomed>,
    /// Where the doomed runner's programs go.
    pub replacement: Option<RunnerId>,
    /// The add-source dialog, while it is open.
    pub origin: Option<super::origin::Modal>,
    /// The user's `catalogue.toml` exists but could not be used.
    pub sources_unreadable: bool,
    /// A source was added: the start's read of the file is older.
    pub sources_saved: bool,
}

/// What a deletion would take from the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doomed {
    Runner(RunnerInfo),
    Component(Installed),
}

/// The prefix of the deletion question's keys.
pub const DELETE_PREFIX: &str = "pirita-delete";

/// The select of the runner a used one's programs move to.
pub fn replacement_key() -> Key {
    Key::named("pirita-delete-replacement")
}

/// What the question about a runner in use asks besides.
pub struct InUse<'a> {
    pub programs: usize,
    /// `None` when no other runner is installed.
    pub to: Option<&'a RunnerId>,
}

/// The question before a deletion. A runner in use asks where its programs go.
pub fn delete_modal(cx: &ViewCx<'_>, doomed: &Doomed, used: Option<InUse<'_>>) -> View {
    let name = match doomed {
        Doomed::Runner(info) => &info.id.0,
        Doomed::Component(item) => &item.tag,
    };
    let title = copy::delete_question(name);
    let Some(used) = used else {
        let spec = Confirm {
            title: &title,
            body: Some(copy::DELETE_BODY),
            verb: copy::DELETE,
            busy: false,
        };
        return confirm(DELETE_PREFIX, spec, cx);
    };
    let words = if used.to.is_some() {
        copy::runner_in_use(used.programs)
    } else {
        copy::runner_without_other(used.programs)
    };
    let mut body = vec![ui::line(DELETE_PREFIX, 0, &words, Role::TextHi, cx)];
    if let Some(to) = used.to {
        body.push(row(
            Key::named("pirita-delete-row"),
            vec![
                ui::title_over_detail("pirita-delete-to", 0, copy::MOVE_THEM_TO, "", cx),
                select(replacement_key(), &to.0, true, cx),
            ],
            RowState::Static,
            cx,
        ));
    }
    let buttons = vec![
        button(
            cancel_key(DELETE_PREFIX),
            copy::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ),
        button(
            confirm_key(DELETE_PREFIX),
            copy::MOVE_AND_DELETE,
            ButtonKind::Destructive,
            used.to.is_some(),
            cx,
        ),
    ];
    ui::dialog(DELETE_PREFIX, &title, body, buttons, cx)
}

/// What the catalogue's workers tell the loop.
#[derive(Debug)]
pub enum Msg {
    Releases(Vec<(String, Vec<Release>)>),
    Progress {
        source: String,
        tag: String,
        done: u64,
    },
    Finished {
        source: String,
        tag: String,
        result: Result<(), Failure>,
    },
    Switched(Result<usize, String>),
    Deleted(Result<(), String>),
    Copied(Result<(), String>),
    Components(Vec<Installed>),
    /// The sources at start: the shipped ones plus the user's file.
    Sources {
        sources: Vec<Source>,
        unreadable: bool,
    },
    /// The result of adding a source: the sources as they now read.
    SourceAdded(Result<Vec<Source>, &'static str>),
}

/// One release the person can download.
#[derive(Clone, Debug, PartialEq)]
pub struct Available {
    pub source: Source,
    pub release: Release,
}

/// The releases of the sources of `runners` (true) or components (false)
/// that are not installed, at most [`SHOWN_PER_SOURCE`] per source.
pub fn available(catalog: &Catalog, dirs: &Dirs, runners: bool) -> Vec<Available> {
    let mut out = Vec::new();
    for source in &catalog.sources {
        if matches!(source.kind, Kind::Runner(_)) != runners {
            continue;
        }
        let Some(releases) = catalog.releases.get(&source.name) else {
            continue;
        };
        out.extend(
            releases
                .iter()
                .filter(|r| {
                    install_dir(dirs, source, &r.tag)
                        .is_some_and(|d| fs::symlink_metadata(d).is_err())
                })
                .take(SHOWN_PER_SOURCE)
                .map(|release| Available {
                    source: source.clone(),
                    release: release.clone(),
                }),
        );
    }
    out
}

/// The offers for the installed Pirita runners that have a newer release.
pub fn offers(
    catalog: &Catalog,
    runners: &[RunnerInfo],
    library: &Library,
) -> Vec<(Offer, String)> {
    let entries: Vec<(&Program, &BaseSettings)> = library
        .entries
        .iter()
        .flat_map(|e| {
            e.file
                .programs
                .iter()
                .map(move |p| (p, &e.file.bottle.base))
        })
        .collect();
    let mut out = Vec::new();
    for info in runners {
        if !matches!(info.source, RunnerSource::Pirita | RunnerSource::Bottles) {
            continue;
        }
        let runner: Runner = info.as_runner();
        for source in catalog
            .sources
            .iter()
            .filter(|s| matches!(s.kind, Kind::Runner(_)))
        {
            let Some(releases) = catalog.releases.get(&source.name) else {
                continue;
            };
            if let Some(offer) = catalogue::update_offer(&runner, releases, &entries) {
                out.push((offer, source.name.clone()));
                break;
            }
        }
    }
    out
}

fn family_text(family: Family) -> &'static str {
    match family {
        Family::Proton => copy::FAMILY_PROTON,
        Family::Wine => copy::FAMILY_WINE,
    }
}

fn origin_text(source: RunnerSource) -> Option<&'static str> {
    match source {
        RunnerSource::Pirita => None,
        RunnerSource::Bottles => Some(copy::FROM_BOTTLES),
        RunnerSource::Steam => Some(copy::FROM_STEAM),
        RunnerSource::System => Some(copy::FROM_SYSTEM),
    }
}

pub fn refresh_key() -> Key {
    Key::named("pirita-catalogue-refresh")
}
pub fn delete_key(index: usize) -> Key {
    Key::indexed("pirita-runner-delete", index as u64)
}
pub fn get_key(index: usize) -> Key {
    Key::indexed("pirita-release-get", index as u64)
}
pub fn cancel_download_key(index: usize) -> Key {
    Key::indexed("pirita-release-cancel", index as u64)
}
pub fn offer_go_key(index: usize) -> Key {
    Key::indexed("pirita-offer-go", index as u64)
}
pub fn offer_later_key(index: usize) -> Key {
    Key::indexed("pirita-offer-later", index as u64)
}
pub fn copy_steam_key(index: usize) -> Key {
    Key::indexed("pirita-runner-copy", index as u64)
}
pub fn delete_component_key(index: usize) -> Key {
    Key::indexed("pirita-component-delete", index as u64)
}

pub fn plate_of(key: &str, label: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    section(
        Key::named(&format!("{key}-plate")),
        label,
        card(Key::named(&format!("{key}-card")), rows, cx),
        cx,
    )
}

/// A plain row of a plate: title, detail, then `trailing` controls.
pub fn plate_line(
    key: Key,
    prefix: &str,
    index: u64,
    title: &str,
    detail: &str,
    trailing: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let mut children = vec![ui::title_over_detail(prefix, index, title, detail, cx)];
    children.extend(trailing);
    tall_row(key, children, RowState::Static, cx)
}

/// [`plate_line`] with the detail in the danger colour, the title's layout
/// kept.
fn error_line(
    key: Key,
    prefix: &str,
    index: u64,
    title: &str,
    detail: &str,
    trailing: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let text = view::col(Key::indexed(&format!("{prefix}-err"), index))
        .grow()
        .child(ui::text(
            Key::indexed(&format!("{prefix}-err-title"), index),
            title,
            cx.theme.type_scale.body,
            Weight::Regular,
            Role::TextHi,
        ))
        .child(ui::text(
            Key::indexed(&format!("{prefix}-err-detail"), index),
            detail,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::Danger,
        ));
    let mut children = vec![text];
    children.extend(trailing);
    tall_row(key, children, RowState::Static, cx)
}

/// What the runners page needs.
pub struct RunnersData<'a> {
    pub runners: &'a [RunnerInfo],
    pub usage: &'a BTreeMap<RunnerId, usize>,
    /// Steam's runners Pirita already holds a copy of.
    pub copied: &'a BTreeSet<RunnerId>,
    pub catalog: &'a Catalog,
    pub available: &'a [Available],
    /// The room right of the page's left edge, for [`celestina_app::page::cards`].
    pub content_width: f32,
}

/// The offers, installed, available and sources plates.
pub fn page(cx: &ViewCx<'_>, data: &RunnersData<'_>) -> View {
    let mut sections: Vec<(View, usize)> = Vec::new();
    for (index, (offer, _)) in data.catalog.offers.iter().enumerate() {
        if data.catalog.dismissed.contains(&offer.to) {
            continue;
        }
        let buttons = view::row(Key::indexed("pirita-offer-buttons", index as u64))
            .gap(cx.theme.spacing.sm)
            .child(button(
                offer_later_key(index),
                copy::NOT_NOW,
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(button(
                offer_go_key(index),
                copy::UPDATE_COPY_AND_SWITCH,
                ButtonKind::Main,
                true,
                cx,
            ));
        let offer_card = card(
            Key::indexed("pirita-offer-card", index as u64),
            vec![plate_line(
                Key::indexed("pirita-offer", index as u64),
                "pirita-offer",
                index as u64,
                &offer.to,
                &copy::update_line(offer.programs.len(), &offer.from.0),
                vec![buttons],
                cx,
            )],
            cx,
        );
        sections.push((offer_card, 1));
    }
    let installed: Vec<View> = data
        .runners
        .iter()
        .enumerate()
        .map(|(index, info)| {
            let users = data.usage.get(&info.id).copied().unwrap_or(0);
            let read_only = matches!(info.source, RunnerSource::Steam | RunnerSource::System);
            let mut origin = origin_text(info.source).map(str::to_owned);
            if read_only {
                origin = Some(format!(
                    "{} · {}",
                    origin.unwrap_or_default(),
                    copy::READ_ONLY
                ));
            }
            let detail =
                copy::runner_line(family_text(info.family), users, origin.as_deref(), None);
            let title = if info.source == RunnerSource::System {
                copy::SYSTEM_WINE.to_owned()
            } else {
                info.id.0.clone()
            };
            let trailing = if removable(info) {
                vec![icon_button(
                    delete_key(index),
                    "user-trash",
                    Label::owned(copy::delete_runner(&info.id.0)),
                    true,
                    cx,
                )]
            } else if info.source == RunnerSource::Steam && !data.copied.contains(&info.id) {
                vec![button(
                    copy_steam_key(index),
                    copy::COPY_TO_PIRITA,
                    ButtonKind::Normal,
                    true,
                    cx,
                )]
            } else {
                Vec::new()
            };
            let line = plate_line(
                Key::indexed("pirita-runner", index as u64),
                "pirita-runner",
                index as u64,
                &title,
                &detail,
                trailing,
                cx,
            );
            if removable(info) {
                ui::context(ui::menu_key("runner", index), line)
            } else {
                line
            }
        })
        .collect();
    let available = available_rows(cx, data.catalog, data.available);
    sections.push((
        plate_of("pirita-installed", copy::INSTALLED, installed, cx),
        data.runners.len().max(1),
    ));
    sections.push((
        plate_of("pirita-available", copy::AVAILABLE, available, cx),
        data.available.len().max(1),
    ));
    sections.push((
        sources_plate(cx, data.catalog, true),
        sources_count(data.catalog, true),
    ));
    celestina_app::page::cards("pirita-runners", data.content_width, sections)
}

/// The rows of the origins card: the sources of one kind, the unreadable note and the add row.
pub fn sources_count(catalog: &Catalog, runners: bool) -> usize {
    let own = catalog
        .sources
        .iter()
        .filter(|s| matches!(s.kind, Kind::Runner(_)) == runners)
        .count();
    own + usize::from(catalog.sources_unreadable) + 1
}

/// The DISPONIBLES rows: a download in progress, a failed one, or a release to get.
pub fn available_rows(cx: &ViewCx<'_>, catalog: &Catalog, list: &[Available]) -> Vec<View> {
    let mut rows = Vec::new();
    if list.is_empty() {
        let words = if catalog.fetching {
            copy::LOADING_CATALOGUE
        } else {
            copy::NOTHING_AVAILABLE
        };
        rows.push(plate_line(
            Key::named("pirita-available-empty"),
            "pirita-available-empty",
            0,
            words,
            "",
            Vec::new(),
            cx,
        ));
    }
    for (index, item) in list.iter().enumerate() {
        let title = format!("{} {}", item.source.name, item.release.tag);
        let download = catalog
            .downloads
            .iter()
            .find(|d| d.source == item.source.name && d.tag == item.release.tag);
        let key = Key::indexed("pirita-release", index as u64);
        let prefix = "pirita-release";
        rows.push(match download {
            Some(d) if d.failed.is_none() => plate_line(
                key,
                prefix,
                index as u64,
                &title,
                &copy::progress_of(d.done, d.total),
                vec![icon_button(
                    cancel_download_key(index),
                    "x",
                    Label::new(copy::CANCEL_DOWNLOAD),
                    true,
                    cx,
                )],
                cx,
            ),
            Some(d) => {
                let words = match &d.failed {
                    Some(Failure::Checksum) => copy::CHECKSUM_FAILED,
                    _ => copy::DOWNLOAD_FAILED,
                };
                error_line(
                    key,
                    prefix,
                    index as u64,
                    &title,
                    words,
                    vec![button(
                        get_key(index),
                        copy::RETRY,
                        ButtonKind::Normal,
                        true,
                        cx,
                    )],
                    cx,
                )
            }
            None => plate_line(
                key,
                prefix,
                index as u64,
                &title,
                &format!(
                    "{}{}",
                    if matches!(item.source.kind, Kind::Runner(Family::Proton)) {
                        copy::FAMILY_PROTON
                    } else if matches!(item.source.kind, Kind::Runner(Family::Wine)) {
                        copy::FAMILY_WINE
                    } else {
                        ""
                    },
                    if item.release.size > 0 {
                        format!(
                            "{}{}",
                            if matches!(item.source.kind, Kind::Runner(_)) {
                                " · "
                            } else {
                                ""
                            },
                            copy::size_text(item.release.size)
                        )
                    } else {
                        String::new()
                    }
                ),
                vec![button_with_icon(
                    get_key(index),
                    "folder-down",
                    copy::DOWNLOAD,
                    ButtonKind::Normal,
                    true,
                    cx,
                )],
                cx,
            ),
        });
    }
    rows
}

/// The sources plate: the catalogue's sources of one page, with the button
/// that adds one at the end of its last row.
pub fn sources_plate(cx: &ViewCx<'_>, catalog: &Catalog, runners: bool) -> View {
    let mut rows: Vec<View> = catalog
        .sources
        .iter()
        .filter(|s| matches!(s.kind, Kind::Runner(_)) == runners)
        .enumerate()
        .map(|(index, source)| {
            plate_line(
                Key::indexed("pirita-source", index as u64),
                "pirita-source",
                index as u64,
                &source.name,
                &super::origin::source_detail(source),
                Vec::new(),
                cx,
            )
        })
        .collect();
    if catalog.sources_unreadable {
        rows.push(plate_line(
            Key::named("pirita-sources-note"),
            "pirita-sources-note",
            0,
            copy::SOURCES_UNREADABLE,
            "",
            Vec::new(),
            cx,
        ));
    }
    // The add button ends the card's last row, not the label line.
    let mut add = row(
        Key::named("pirita-sources-add-row"),
        vec![
            view::row(Key::named("pirita-sources-fill")).grow(),
            button_with_icon(
                super::origin::add_key(),
                "plus",
                copy::ADD_ORIGIN,
                ButtonKind::Normal,
                true,
                cx,
            ),
        ],
        RowState::Static,
        cx,
    );
    add.style.align_items = taffy::AlignItems::CENTER;
    rows.push(add);
    plate_of("pirita-sources", copy::SOURCES, rows, cx)
}

/// The words of a refused deletion.
fn refusal(error: DeleteError) -> String {
    match error {
        DeleteError::Running => copy::NOTICE_CLOSE_FIRST.to_owned(),
        DeleteError::Other(text) => text,
    }
}

impl Pirita {
    /// Reads the catalogue's releases on a worker.
    pub(super) fn catalogue_fetch(&mut self) {
        let (Some(dirs), false) = (self.dirs.clone(), self.catalog.fetching) else {
            return;
        };
        let host = tools::check(&self.path);
        let Some(curl) = host.curl else {
            return;
        };
        self.catalog.fetching = true;
        let sources = self.catalog.sources.clone();
        self.spawn("pirita-catalogue", move |post| {
            let mut found = Vec::new();
            let cancel = CancellationToken::new();
            let _ = fs::create_dir_all(&dirs.tools);
            for source in sources {
                let path = dirs.tools.join("releases.json");
                let url = catalogue::releases_url(&source);
                let got = download::fetch(
                    &curl,
                    &url,
                    &path,
                    MAX_JSON_BYTES as u64,
                    &mut |_| {},
                    &cancel,
                );
                let bytes = got.ok().and_then(|_| fs::read(&path).ok());
                let _ = fs::remove_file(&path);
                if let Some(releases) =
                    bytes.and_then(|b| catalogue::parse_releases(&b, &source).ok())
                {
                    found.push((source.name.clone(), releases));
                }
            }
            let _ = post(Message::Catalogue(Msg::Releases(found)));
        });
    }

    /// Reads the installed components on a worker.
    pub(super) fn components_read(&self) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        self.spawn("pirita-components", move |post| {
            let _ = post(Message::Catalogue(Msg::Components(
                super::components::read(&dirs),
            )));
        });
    }

    /// Starts downloading `item`; `then` switches those programs afterwards.
    pub(super) fn catalogue_download(&mut self, item: Available, then: Option<Offer>) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        self.catalog
            .downloads
            .retain(|d| !(d.source == item.source.name && d.tag == item.release.tag));
        let cancel = CancellationToken::new();
        self.catalog.downloads.push(Download {
            source: item.source.name.clone(),
            tag: item.release.tag.clone(),
            done: 0,
            total: item.release.size,
            failed: None,
            cancel: cancel.clone(),
            then,
        });
        let host = tools::check(&self.path);
        self.spawn("pirita-download", move |post| {
            let mut last = 0u64;
            let (name, tag) = (item.source.name.clone(), item.release.tag.clone());
            let result = install_release(
                &dirs,
                &host,
                &item.source,
                &item.release,
                &mut |done| {
                    if done >= last + (1 << 20) {
                        last = done;
                        let _ = post(Message::Catalogue(Msg::Progress {
                            source: name.clone(),
                            tag: tag.clone(),
                            done,
                        }));
                    }
                },
                &cancel,
            );
            let _ = post(Message::Catalogue(Msg::Finished {
                source: name,
                tag,
                result,
            }));
        });
    }

    fn runner_folders(&self, ids: &[&RunnerId]) -> Vec<PathBuf> {
        ids.iter()
            .filter_map(|id| find(&self.runners, id).map(|runner| runner.dir.clone()))
            .collect()
    }

    fn catalogue_switch(&mut self, offer: Offer) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        let folders = affected(&self.library, &offer.from);
        let (from, to) = (offer.from, RunnerId(offer.to));
        let mut held = folders.clone();
        held.extend(self.runner_folders(&[&from, &to]));
        let Some(claim) = self.claim(&held) else {
            return;
        };
        self.spawn_job("pirita-switch", claim, move || {
            let cancel = CancellationToken::new();
            let stamp = utc_stamp(pirita_io::watch::session::unix_now());
            let result = update_runner(&dirs, &folders, &from, &to, &stamp, &cancel);
            Message::Catalogue(Msg::Switched(result))
        });
    }

    /// A click on the runners or components pages; whether `key` was theirs.
    pub(super) fn catalogue_pressed(&mut self, key: Key) -> bool {
        let Some(dirs) = self.dirs.clone() else {
            return false;
        };
        let runners = matches!(self.page(), super::nav::Page::Runners);
        if key == refresh_key() {
            self.catalogue_fetch();
            return true;
        }
        let list = available(&self.catalog, &dirs, runners);
        if let Some(index) = (0..self.catalog.offers.len()).find(|i| offer_go_key(*i) == key) {
            let Some((offer, source)) = self.catalog.offers.get(index).cloned() else {
                return true;
            };
            let target = RunnerId(offer.to.clone());
            if self.runners.iter().any(|r| r.id == target) {
                self.catalogue_switch(offer);
            } else if let Some(item) = list
                .iter()
                .find(|a| a.source.name == source && a.release.tag == offer.to)
                .cloned()
            {
                self.catalogue_download(item, Some(offer));
            }
        } else if let Some(index) =
            (0..self.catalog.offers.len()).find(|i| offer_later_key(*i) == key)
        {
            if let Some((offer, _)) = self.catalog.offers.get(index) {
                self.catalog.dismissed.insert(offer.to.clone());
            }
        } else if let Some(index) = (0..list.len()).find(|i| get_key(*i) == key) {
            if let Some(item) = list.get(index).cloned() {
                self.catalogue_download(item, None);
            }
        } else if let Some(index) = (0..list.len()).find(|i| cancel_download_key(*i) == key) {
            if let Some(item) = list.get(index) {
                if let Some(d) = self
                    .catalog
                    .downloads
                    .iter()
                    .find(|d| d.source == item.source.name && d.tag == item.release.tag)
                {
                    d.cancel.cancel();
                }
            }
        } else if let Some(index) = (0..self.runners.len()).find(|i| delete_key(*i) == key) {
            if let Some(info) = self.runners.get(index).cloned() {
                self.ask_delete(Doomed::Runner(info));
            }
        } else if let Some(index) = (0..self.runners.len()).find(|i| copy_steam_key(*i) == key) {
            if let Some(info) = self.runners.get(index).cloned() {
                // One copy of a runner at a time: two would share the partial folder.
                if let Some(claim) = self.claim(std::slice::from_ref(&info.dir)) {
                    self.spawn_job("pirita-copy-runner", claim, move || {
                        let done = copy_steam(&dirs, &info, &CancellationToken::new()).map(|_| ());
                        Message::Catalogue(Msg::Copied(done))
                    });
                }
            }
        } else if let Some(index) =
            (0..self.catalog.installed.len()).find(|i| delete_component_key(*i) == key)
        {
            if let Some(item) = self.catalog.installed.get(index).cloned() {
                self.ask_delete(Doomed::Component(item));
            }
        } else {
            return false;
        }
        true
    }

    /// Opens the deletion question; a runner starts with another to move to,
    /// one of its own family when there is one.
    pub(super) fn ask_delete(&mut self, doomed: Doomed) {
        self.catalog.replacement = match &doomed {
            Doomed::Runner(info) => {
                let others = || self.runners.iter().filter(|r| r.id != info.id);
                others()
                    .find(|r| r.family == info.family)
                    .or_else(|| others().next())
                    .map(|r| r.id.clone())
            }
            Doomed::Component(_) => None,
        };
        self.catalog.doomed = Some(doomed);
    }

    /// The person said yes to the deletion question.
    pub(super) fn delete_confirmed(&mut self) {
        let (Some(doomed), Some(dirs)) = (self.catalog.doomed.take(), self.dirs.clone()) else {
            return;
        };
        match doomed {
            Doomed::Runner(info) => {
                let library = self.library.clone();
                let to = self.catalog.replacement.take();
                let folders = affected(&library, &info.id);
                if folders.iter().any(|dir| !self.live_in(dir).is_empty()) {
                    self.spawn("pirita-delete-refused", |post| {
                        let refused = Err(copy::NOTICE_CLOSE_FIRST.to_owned());
                        post(Message::Catalogue(Msg::Deleted(refused)));
                    });
                    return;
                }
                let mut held = folders.clone();
                held.push(info.dir.clone());
                held.extend(
                    to.as_ref()
                        .map(|to| self.runner_folders(&[to]))
                        .unwrap_or_default(),
                );
                let Some(claim) = self.claim(&held) else {
                    return;
                };
                self.spawn_job("pirita-delete", claim, move || {
                    let usage = usage_of(&library);
                    let result = match to {
                        Some(to) if !can_delete(&info, &usage) => {
                            let stamp = utc_stamp(pirita_io::watch::session::unix_now());
                            let cancel = CancellationToken::new();
                            replace_and_delete(&dirs, &library, &info, &to, &stamp, &cancel)
                        }
                        _ => delete_runner(&dirs, &info, &usage),
                    };
                    Message::Catalogue(Msg::Deleted(result.map_err(refusal)))
                });
            }
            Doomed::Component(item) => {
                let uses = component_usage(&self.library, &item);
                self.spawn("pirita-delete", move |post| {
                    let _ = post(Message::Catalogue(Msg::Deleted(super::components::delete(
                        &dirs, &item, uses,
                    ))));
                });
            }
        }
    }

    pub(super) fn catalogue_message(&mut self, msg: Msg, cx: &mut AppCx<'_>) {
        match msg {
            Msg::Releases(found) => {
                self.catalog.fetching = false;
                self.catalog.fetched = true;
                if found.is_empty() {
                    Self::notice(cx, copy::NOTICE_CATALOGUE_FAILED, true);
                }
                self.catalog.releases = found.into_iter().collect();
                self.catalog.offers = offers(&self.catalog, &self.runners, &self.library);
            }
            Msg::Progress { source, tag, done } => {
                if let Some(d) = self
                    .catalog
                    .downloads
                    .iter_mut()
                    .find(|d| d.source == source && d.tag == tag)
                {
                    d.done = done;
                }
            }
            Msg::Finished {
                source,
                tag,
                result,
            } => {
                let then = self
                    .catalog
                    .downloads
                    .iter()
                    .find(|d| d.source == source && d.tag == tag)
                    .and_then(|d| d.then.clone());
                match result {
                    Ok(()) => {
                        self.catalog
                            .downloads
                            .retain(|d| !(d.source == source && d.tag == tag));
                        self.read_runners();
                        self.components_read();
                        if let Some(offer) = then {
                            self.catalogue_switch(offer);
                        }
                    }
                    Err(Failure::Cancelled) => {
                        self.catalog
                            .downloads
                            .retain(|d| !(d.source == source && d.tag == tag));
                    }
                    Err(failure) => {
                        if let Some(d) = self
                            .catalog
                            .downloads
                            .iter_mut()
                            .find(|d| d.source == source && d.tag == tag)
                        {
                            d.failed = Some(failure);
                        }
                    }
                }
            }
            Msg::Sources {
                sources,
                unreadable,
            } => {
                // A save that already answered read the file after this read did.
                if !self.catalog.sources_saved {
                    self.catalog.sources = sources;
                    self.catalog.sources_unreadable = unreadable;
                }
            }
            Msg::SourceAdded(result) => {
                // Only the dialog that saved closes; one opened since keeps its text.
                let saving = self.catalog.origin.as_ref().is_some_and(|m| m.saving);
                match result {
                    Ok(sources) => {
                        self.catalog.sources = sources;
                        self.catalog.sources_saved = true;
                        if saving {
                            self.catalog.origin = None;
                        }
                        Self::notice(cx, copy::NOTICE_ORIGIN_ADDED, false);
                    }
                    Err(words) => {
                        if let Some(modal) = self.catalog.origin.as_mut().filter(|_| saving) {
                            modal.error = Some(words);
                            modal.saving = false;
                        }
                    }
                }
            }
            Msg::Switched(result) => match result {
                Ok(_) => {
                    Self::notice(cx, copy::NOTICE_UPDATE_DONE, false);
                    self.reload();
                    self.read_runners();
                }
                Err(_) => Self::notice(cx, copy::NOTICE_UPDATE_FAILED, true),
            },
            Msg::Deleted(result) => {
                match result {
                    Ok(()) => {}
                    Err(why) => Self::refused(cx, &why, copy::NOTICE_DELETE_FAILED),
                }
                // Deleting a used runner also rewrote manifests.
                self.reload();
                self.read_runners();
                self.components_read();
            }
            Msg::Copied(result) => {
                match result {
                    Ok(()) => Self::notice(cx, copy::NOTICE_RUNNER_COPIED, false),
                    Err(_) => Self::notice(cx, copy::NOTICE_RUNNER_COPY_FAILED, true),
                }
                self.read_runners();
            }
            Msg::Components(list) => self.catalog.installed = list,
        }
    }
}
