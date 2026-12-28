//! The Mantenimiento page: the six cleanup rows with real sizes and a checkbox, and the
//! confirmation that lists what goes before anything is removed.

use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    time::Duration,
};

use celestina_app::{
    controls::{button_with_icon, check_capsule, ButtonKind},
    AppCx, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{row as list_row, Cut, Lead, RowSpec};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::control;
use celestina_ui::{view, Align, Key};
use malaquita_core::{
    alpm_read::{AlpmDb, PackageDb},
    cleanup::{parse_journal_usage, size_rows, CleanRow, Disabled, Inputs, RealFs, RowId},
    flatpak::{parse_ref_sizes, parse_unused_dry_run, Installation, Ref},
    install::HelperState,
    leftovers::trash::Report,
    run::flatpak::unused_dry_run,
};

use crate::{
    copy,
    dialogs::{CleanConfirm, Dialog},
    exec,
    jobs::Job,
    leftovers::forget_unlisted,
    leftovers::section::{read_remains, remains_event, remains_view, Remains, RemainsEvent},
    section::{Load, PageRequest, SectionMessage, SectionView},
    source::Env,
    widgets::{blank, flat_column, helper_hint, id_of, plate, style, Scroller},
};

/// User-cache directories shown before «Otras N carpetas».
const FIRST_DIRS: usize = 10;

/// The rows and the runtimes their Flatpak row would remove.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaintenanceRead {
    pub rows: Vec<CleanRow>,
    pub runtimes: Vec<(Installation, Ref)>,
}

/// Reads the real machine; blocks.
pub fn read_system() -> MaintenanceRead {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let packages = AlpmDb::open()
        .ok()
        .map(|db| db.installed())
        .unwrap_or_default();
    let mut installed: HashSet<String> = packages.iter().map(|p| p.name.clone()).collect();
    let timeout = Duration::from_secs(30);
    let orphans: Vec<(String, u64)> = exec::which("pacman")
        .and_then(|p| exec::capture(&p, &["-Qdtq"], timeout, 1 << 20).ok())
        .map(|got| {
            got.stdout
                .lines()
                .map(|name| {
                    let size = packages
                        .iter()
                        .find(|p| p.name == name)
                        .map_or(0, |p| p.installed_size);
                    (name.to_owned(), size)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut runtimes: Vec<(Installation, Ref)> = Vec::new();
    let mut sized: Vec<(Ref, u64)> = Vec::new();
    let mut computed = true;
    if let Some(flatpak) = exec::which("flatpak") {
        let sizes = exec::capture(
            &flatpak,
            &["list", "--runtime", "--columns=ref,size"],
            timeout,
            1 << 20,
        )
        .map(|got| parse_ref_sizes(&got.stdout))
        .unwrap_or_default();
        for installation in [Installation::User, Installation::System] {
            match unused_dry_run(&flatpak, &installation)
                .ok()
                .and_then(|t| parse_unused_dry_run(&t))
            {
                Some(refs) => {
                    for r in refs {
                        let size = sizes
                            .iter()
                            .find(|(name, _)| {
                                name.starts_with(&format!("{}/", r.id))
                                    && name.ends_with(&format!("/{}", r.branch))
                            })
                            .map_or(0, |(_, s)| *s);
                        sized.push((r.clone(), size));
                        runtimes.push((installation.clone(), r));
                    }
                }
                None => computed = false,
            }
        }
        installed.extend(
            exec::capture(
                &flatpak,
                &["list", "--columns=application"],
                timeout,
                1 << 20,
            )
            .map(|got| got.stdout.lines().map(str::to_owned).collect::<Vec<_>>())
            .unwrap_or_default(),
        );
    } else {
        computed = false;
    }
    let journal = exec::which("journalctl")
        .and_then(|j| exec::capture(&j, &["--disk-usage"], timeout, 1 << 16).ok())
        .and_then(|got| parse_journal_usage(&got.stdout));
    let pacman_cache = PathBuf::from("/var/cache/pacman/pkg");
    let paru_clone = home.join(".cache/paru/clone");
    let user_cache = home.join(".cache");
    let rows = size_rows(
        &RealFs,
        &Inputs {
            pacman_cache: &pacman_cache,
            paru_clone: &paru_clone,
            user_cache: &user_cache,
            installed: &installed,
            orphans: &orphans,
            unused_runtimes: computed.then_some(sized.as_slice()),
            journal_bytes: journal,
        },
    );
    MaintenanceRead { rows, runtimes }
}

/// A worker's answer.
#[derive(Debug)]
pub enum Msg {
    Read(MaintenanceRead),
    Remains(Remains),
}

fn scroll_key() -> Key {
    Key::named("malaquita-maint-scroll")
}
pub fn clean_key() -> Key {
    Key::named("malaquita-maint-clean")
}
pub fn row_key(index: usize) -> Key {
    Key::indexed("malaquita-maint-row", index as u64)
}
pub fn dir_key(index: usize) -> Key {
    Key::indexed("malaquita-maint-dir", index as u64)
}
fn dirs_key() -> Key {
    Key::named("malaquita-maint-dirs")
}

/// The page.
pub struct Maintenance {
    env: Env,
    load: Load<MaintenanceRead>,
    remains: Load<Remains>,
    /// The leftovers the person ticked or unticked, by folder.
    choices: BTreeMap<PathBuf, bool>,
    /// What the last move to the Trash said.
    trash: Report,
    dirs_open: bool,
    helper: Option<HelperState>,
    requests: Vec<PageRequest>,
    scroller: Scroller,
}

/// The page of this section.
pub fn page(env: &Env) -> Box<dyn SectionView> {
    Box::new(Maintenance::new(env.clone()))
}

fn row_words(row: &CleanRow) -> (&'static str, String) {
    match row.id {
        RowId::PacmanCache => (
            copy::maintenance::PACMAN_CACHE,
            copy::maintenance::pacman_cache(row.items.len()),
        ),
        RowId::ParuCache => (
            copy::maintenance::PARU_CACHE,
            copy::maintenance::paru_cache(row.items.len()),
        ),
        RowId::Orphans => (
            copy::maintenance::ORPHANS,
            copy::maintenance::orphans(row.items.len()),
        ),
        RowId::FlatpakRuntimes => (
            copy::maintenance::RUNTIMES,
            copy::maintenance::runtimes(row.items.len()),
        ),
        RowId::Journal => (
            copy::maintenance::JOURNAL,
            copy::maintenance::journal(row.size),
        ),
        RowId::UserCache => (
            copy::maintenance::USER_CACHE,
            copy::maintenance::USER_CACHE_TEXT.to_owned(),
        ),
    }
}

impl Maintenance {
    pub fn new(env: Env) -> Maintenance {
        Maintenance {
            env,
            load: Load::Idle,
            remains: Load::Idle,
            trash: Report::default(),
            choices: BTreeMap::new(),
            dirs_open: false,
            helper: None,
            requests: Vec::new(),
            scroller: Scroller::default(),
        }
    }

    fn start(&mut self) {
        self.load = Load::Loading;
        let source = std::sync::Arc::clone(&self.env.source);
        if let Err(error) = self.env.workers.spawn(
            move || Msg::Read(source.maintenance()),
            |msg| crate::app::Message::Section(SectionMessage::Maintenance(msg)),
        ) {
            eprintln!("malaquita: no thread for the maintenance rows: {error}");
        }
    }

    /// The leftovers are read apart: the cleanup rows do not wait for them.
    fn start_remains(&mut self) {
        self.remains = Load::Loading;
        let source = std::sync::Arc::clone(&self.env.source);
        let calisto = std::sync::Arc::clone(&self.env.calisto);
        if let Err(error) = self.env.workers.spawn(
            move || Msg::Remains(read_remains(&*source, &*calisto)),
            |msg| crate::app::Message::Section(SectionMessage::Maintenance(msg)),
        ) {
            eprintln!("malaquita: no thread for the leftovers: {error}");
        }
    }

    pub fn read_leftovers(&mut self, mut remains: Remains) {
        forget_unlisted(&mut self.choices, &remains.rows);
        remains.keep(&self.choices);
        self.remains = Load::Ready(remains);
    }

    pub fn read(&mut self, read: MaintenanceRead) {
        self.load = Load::Ready(read);
    }

    pub fn data(&self) -> Option<&MaintenanceRead> {
        self.load.ready()
    }

    fn data_mut(&mut self) -> Option<&mut MaintenanceRead> {
        match &mut self.load {
            Load::Ready(read) => Some(read),
            _ => None,
        }
    }

    fn blocked(&self) -> Option<&HelperState> {
        self.helper.as_ref().filter(|s| **s != HelperState::Ready)
    }

    /// Whether a chosen row needs the helper.
    fn chosen_privileged(rows: &[CleanRow]) -> bool {
        rows.iter().any(|r| {
            matches!(r.id, RowId::PacmanCache | RowId::Orphans | RowId::Journal)
                && (r.chosen_size() > 0 || !r.chosen().is_empty())
        })
    }

    /// Everything chosen and what it frees, bytes.
    pub fn selected_total(&self) -> u64 {
        self.data()
            .map_or(0, |r| r.rows.iter().map(CleanRow::chosen_size).sum())
    }

    /// The confirmation of what is chosen; `None` when nothing is.
    pub fn confirmation(&self) -> Option<Dialog> {
        let read = self.data()?;
        let rows: Vec<CleanRow> = read
            .rows
            .iter()
            .filter(|r| r.chosen_size() > 0 || !r.chosen().is_empty())
            .cloned()
            .collect();
        if rows.is_empty() {
            return None;
        }
        let mut lines = Vec::new();
        for row in &rows {
            let (title, _) = row_words(row);
            if row.id == RowId::UserCache {
                lines.extend(
                    row.chosen()
                        .iter()
                        .map(|i| (format!("~/.cache/{}", i.label), i.size)),
                );
            } else {
                lines.push((title.to_owned(), row.chosen_size()));
            }
        }
        let total = rows.iter().map(CleanRow::chosen_size).sum();
        Some(Dialog::Clean(CleanConfirm {
            lines,
            total,
            permanent: rows.iter().any(|r| r.id.is_user_owned()),
            privileged: Self::chosen_privileged(&rows),
            job: Job::clean(&rows, &read.runtimes),
        }))
    }
}

impl SectionView for Maintenance {
    fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let Some(read) = self.data() else {
            return blank(
                "malaquita-maint-loading",
                "eraser",
                true,
                copy::maintenance::LOADING_TITLE,
                copy::maintenance::LOADING_TEXT,
                None,
                cx,
            );
        };
        let width = area.0;
        let inner = width - 2.0 * theme.metrics.plate_padding;
        // Where a row's content starts inside its card.
        let row_inset = theme.metrics.plate_padding + theme.spacing.sm;
        let mut content = flat_column(Key::named("malaquita-maint-col"), width, theme);
        if let Some(state) = self.blocked() {
            content = content.children(helper_hint(state, width, cx));
        }
        let total = self.selected_total();
        let text = view::text(
            Key::named("malaquita-maint-selected-text"),
            &copy::maintenance::selected(total),
            style(
                theme.type_scale.row_title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        )
        .elide()
        .grow()
        .min_width(0.0);
        let blocked = self.blocked().is_some() && Self::chosen_privileged(&read.rows);
        content = content.child(
            view::row(Key::named("malaquita-maint-bar"))
                .padding_xy(row_inset, 0.0)
                .gap(theme.spacing.sm)
                .align(Align::Center)
                .child(text)
                .child(button_with_icon(
                    clean_key(),
                    "eraser",
                    copy::maintenance::CLEAN,
                    ButtonKind::Main,
                    total > 0 && !blocked,
                    cx,
                )),
        );
        let size_style = style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            true,
            Role::TextLo,
        );
        let mut rows = Vec::new();
        for (index, row) in read.rows.iter().enumerate() {
            let (title, sub) = row_words(row);
            let seed = id_of(&format!("maint{index}"));
            let enabled = row.disabled.is_none() && row.id != RowId::UserCache;
            let lead = if row.id == RowId::UserCache {
                // Keeps the heading in the column of the titles below.
                Lead::View(
                    view::row(Key::indexed("malaquita-maint-nolead", seed))
                        .width(control::CHECK_CAPSULE_WIDTH),
                )
            } else {
                Lead::View(check_capsule(row_key(index), row.selected, enabled, cx).label(title))
            };
            let detail = match row.disabled {
                Some(Disabled::BelowThreshold) => copy::maintenance::BELOW.to_owned(),
                Some(Disabled::CouldNotCompute) => copy::maintenance::COULD_NOT.to_owned(),
                None => sub,
            };
            let spec = RowSpec {
                lead,
                title,
                detail: Some(&detail),
                detail_cut: Cut::Wrap,
                selected: false,
                enabled: true,
                trailing: vec![view::text(
                    Key::indexed("malaquita-maint-size", seed),
                    &copy::size::binary(row.size),
                    size_style,
                )],
            };
            let mut line =
                list_row(Key::indexed("malaquita-maint-line", seed), spec, cx).width(inner);
            // Only its checkbox takes input.
            line.interactive = false;
            line.focusable = false;
            rows.push(line);
            if row.id == RowId::UserCache {
                let shown = if self.dirs_open {
                    row.items.len()
                } else {
                    row.items.len().min(FIRST_DIRS)
                };
                for (at, item) in row.items.iter().take(shown).enumerate() {
                    let dseed = id_of(&format!("dir{at}"));
                    let path = format!("~/.cache/{}", item.label);
                    let mut dir = view::row(Key::indexed("malaquita-maint-dir-line", dseed))
                        .width(inner)
                        .height(theme.metrics.floating_row)
                        .gap(theme.spacing.md)
                        .padding_xy(theme.spacing.sm, 0.0)
                        .align(Align::Center);
                    dir = dir
                        .child(
                            check_capsule(dir_key(at), item.selected, true, cx)
                                .label(path.clone())
                                .shrink(0.0),
                        )
                        .child(
                            view::text(
                                Key::indexed("malaquita-maint-dir-name", dseed),
                                &path,
                                style(
                                    theme.type_scale.row_secondary,
                                    Weight::Regular,
                                    false,
                                    Role::TextHi,
                                ),
                            )
                            .elide_middle()
                            .min_width(0.0),
                        )
                        .child(
                            view::text(
                                Key::indexed("malaquita-maint-dir-size", dseed),
                                &copy::size::binary(item.size),
                                size_style,
                            )
                            .shrink(0.0),
                        );
                    rows.push(dir);
                }
                if row.items.len() > FIRST_DIRS {
                    let more = celestina_app::controls::button(
                        dirs_key(),
                        &copy::maintenance::other_dirs(
                            self.dirs_open,
                            row.items.len() - FIRST_DIRS,
                        ),
                        ButtonKind::Cancel,
                        true,
                        cx,
                    );
                    rows.push(
                        view::col(Key::named("malaquita-maint-more"))
                            .width(inner)
                            .padding_xy(theme.spacing.sm, 0.0)
                            .child(more),
                    );
                }
            }
        }
        content = content.child(plate(Key::named("malaquita-maint-card"), rows, width, cx));
        if let Some(remains) = self.remains.ready() {
            content = content.children(remains_view(remains, &self.trash, width, cx));
        }
        self.scroller.view(scroll_key(), content, area.1)
    }

    fn event(&mut self, ev: &UiEvent, _cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::Scroll(..) => self.scroller.event(ev),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let key = *key;
                if let Load::Ready(remains) = &mut self.remains {
                    match remains_event(remains, ev) {
                        Some(RemainsEvent::Run(job)) => {
                            self.trash = Report::default();
                            self.requests.push(PageRequest::Run(job));
                            return true;
                        }
                        Some(RemainsEvent::Reload) => {
                            self.start_remains();
                            return true;
                        }
                        Some(RemainsEvent::Changed(path, marked)) => {
                            self.choices.insert(path, marked);
                            return true;
                        }
                        None => {}
                    }
                }
                if key == clean_key() {
                    if let Some(dialog) = self.confirmation() {
                        self.requests.push(PageRequest::Confirm(Box::new(dialog)));
                    }
                    return true;
                }
                if key == dirs_key() {
                    self.dirs_open = !self.dirs_open;
                    return true;
                }
                let Some(read) = self.data_mut() else {
                    return false;
                };
                for (index, row) in read.rows.iter_mut().enumerate() {
                    if key == row_key(index) && row.disabled.is_none() {
                        row.selected = !row.selected;
                        return true;
                    }
                    if row.id == RowId::UserCache {
                        for (at, item) in row.items.iter_mut().enumerate() {
                            if key == dir_key(at) {
                                item.selected = !item.selected;
                                return true;
                            }
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn message(&mut self, msg: SectionMessage, _cx: &mut AppCx<'_>) {
        match msg {
            SectionMessage::Maintenance(Msg::Read(read)) => self.read(read),
            SectionMessage::Maintenance(Msg::Remains(remains)) => self.read_leftovers(remains),
            _ => {}
        }
    }

    fn shown(&mut self) {
        if matches!(self.load, Load::Idle) {
            self.start();
        }
        if matches!(self.remains, Load::Idle) {
            self.start_remains();
        }
    }

    fn invalidate(&mut self) {
        if !matches!(self.load, Load::Loading) {
            self.load = Load::Idle;
        }
        if !matches!(self.remains, Load::Loading) {
            self.remains = Load::Idle;
        }
    }

    fn trashed(&mut self, report: &Report) {
        self.trash = report.clone();
        for (path, _) in &report.moved {
            self.choices.remove(path);
        }
    }

    fn set_helper(&mut self, state: &HelperState) {
        self.helper = Some(state.clone());
    }

    fn take_requests(&mut self) -> Vec<PageRequest> {
        std::mem::take(&mut self.requests)
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }
}
