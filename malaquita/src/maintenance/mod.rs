//! The Mantenimiento page: the six cleanup rows with real sizes and a checkbox, and the
//! confirmation that lists what goes before anything is removed.

use std::{collections::HashSet, path::PathBuf, time::Duration};

use celestina_app::{
    controls::{button_with_icon, check_capsule, ButtonKind},
    AppCx, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, spacing};
use celestina_ui::{view, Key};
use malaquita_core::{
    alpm_read::{AlpmDb, PackageDb},
    cleanup::{parse_journal_usage, size_rows, CleanRow, Disabled, Inputs, RealFs, RowId},
    flatpak::{parse_ref_sizes, parse_unused_dry_run, Installation, Ref},
    install::HelperState,
    run::flatpak::unused_dry_run,
};
use taffy::AlignItems;

use crate::{
    copy,
    dialogs::{CleanConfirm, Dialog},
    exec,
    jobs::Job,
    section::{Load, PageRequest, SectionMessage, SectionView},
    source::Env,
    widgets::{blank, helper_hint, id_of, style, Scroller, Stack, TALL_ROW},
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
                "loader-circle",
                copy::maintenance::LOADING_TITLE,
                copy::maintenance::LOADING_TEXT,
                Vec::new(),
                area,
                theme,
            );
        };
        let width = area.0;
        let inner = width - 2.0 * spacing::CARD_INSET;
        let mut stack = Stack::new(Key::named("malaquita-maint-col"), width);
        if let Some(state) = self.blocked() {
            if let Some((note, height)) = helper_hint(state, width, theme) {
                stack.push(note, height);
            }
        }
        let total = self.selected_total();
        let mut bar = view::row(Key::named("malaquita-maint-bar")).gap(spacing::SM);
        bar.style.align_items = AlignItems::CENTER;
        let mut text = view::row(Key::named("malaquita-maint-selected")).grow();
        text.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        text = text.child(view::text(
            Key::named("malaquita-maint-selected-text"),
            &copy::maintenance::selected(total),
            style(
                theme.type_scale.row_title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        ));
        let blocked = self.blocked().is_some() && Self::chosen_privileged(&read.rows);
        bar = bar.child(text).child(button_with_icon(
            clean_key(),
            "eraser",
            copy::maintenance::CLEAN,
            ButtonKind::Main,
            total > 0 && !blocked,
            cx,
        ));
        stack.push(bar, control::CAPSULE_BUTTON_HEIGHT);
        let mut rows = Vec::new();
        let mut height = 2.0 * spacing::CARD_INSET;
        for (index, row) in read.rows.iter().enumerate() {
            let (title, sub) = row_words(row);
            let seed = id_of(&format!("maint{index}"));
            let enabled = row.disabled.is_none() && row.id != RowId::UserCache;
            let mut line = view::row(Key::indexed("malaquita-maint-line", seed))
                .width(inner)
                .height(TALL_ROW)
                .gap(spacing::MD);
            line.style.align_items = AlignItems::CENTER;
            line.style.padding.left = taffy::LengthPercentage::length(spacing::SM);
            line.style.padding.right = taffy::LengthPercentage::length(spacing::SM);
            if row.id != RowId::UserCache {
                line = line
                    .child(check_capsule(row_key(index), row.selected, enabled, cx).label(title));
            }
            let note = match row.disabled {
                Some(Disabled::BelowThreshold) => copy::maintenance::BELOW.to_owned(),
                Some(Disabled::CouldNotCompute) => copy::maintenance::COULD_NOT.to_owned(),
                None => sub,
            };
            let mut words = view::col(Key::indexed("malaquita-maint-words", seed)).grow();
            words.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
            words = words
                .child(view::text(
                    Key::indexed("malaquita-maint-title", seed),
                    title,
                    style(
                        theme.type_scale.row_title,
                        Weight::Regular,
                        false,
                        Role::TextHi,
                    ),
                ))
                .child(view::text(
                    Key::indexed("malaquita-maint-sub", seed),
                    &celestina_app::table::cut_to_width(
                        &note,
                        theme.type_scale.row_secondary,
                        inner - 160.0,
                    ),
                    style(
                        theme.type_scale.row_secondary,
                        Weight::Regular,
                        false,
                        Role::TextLo,
                    ),
                ));
            line = line.child(words).child(view::text(
                Key::indexed("malaquita-maint-size", seed),
                &copy::size::binary(row.size),
                style(
                    theme.type_scale.row_secondary,
                    Weight::Regular,
                    true,
                    Role::TextLo,
                ),
            ));
            rows.push(line);
            height += TALL_ROW;
            if row.id == RowId::UserCache {
                let shown = if self.dirs_open {
                    row.items.len()
                } else {
                    row.items.len().min(FIRST_DIRS)
                };
                for (at, item) in row.items.iter().take(shown).enumerate() {
                    let dseed = id_of(&format!("dir{at}"));
                    let mut dir = view::row(Key::indexed("malaquita-maint-dir-line", dseed))
                        .width(inner)
                        .height(control::CAPSULE_BUTTON_HEIGHT + spacing::XS)
                        .gap(spacing::MD);
                    dir.style.align_items = AlignItems::CENTER;
                    dir.style.padding.left = taffy::LengthPercentage::length(spacing::SM);
                    dir = dir
                        .child(
                            check_capsule(dir_key(at), item.selected, true, cx)
                                .label(format!("~/.cache/{}", item.label)),
                        )
                        .child(view::text(
                            Key::indexed("malaquita-maint-dir-name", dseed),
                            &format!("~/.cache/{}", item.label),
                            style(
                                theme.type_scale.row_secondary,
                                Weight::Regular,
                                false,
                                Role::TextHi,
                            ),
                        ))
                        .child(view::text(
                            Key::indexed("malaquita-maint-dir-size", dseed),
                            &copy::size::binary(item.size),
                            style(
                                theme.type_scale.row_secondary,
                                Weight::Regular,
                                true,
                                Role::TextLo,
                            ),
                        ));
                    rows.push(dir);
                    height += control::CAPSULE_BUTTON_HEIGHT + spacing::XS;
                }
                if row.items.len() > FIRST_DIRS {
                    rows.push(celestina_app::controls::button(
                        dirs_key(),
                        &copy::maintenance::other_dirs(
                            self.dirs_open,
                            row.items.len() - FIRST_DIRS,
                        ),
                        ButtonKind::Cancel,
                        true,
                        cx,
                    ));
                    height += control::CAPSULE_BUTTON_HEIGHT;
                }
            }
        }
        stack.push(
            celestina_app::controls::card(Key::named("malaquita-maint-card"), rows, cx)
                .width(width),
            height,
        );
        let (content, total_height) = stack.finish();
        self.scroller
            .view(scroll_key(), content, total_height, area.1)
    }

    fn event(&mut self, ev: &UiEvent, _cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::Scroll(..) => self.scroller.event(ev),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let key = *key;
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
        if let SectionMessage::Maintenance(Msg::Read(read)) = msg {
            self.read(read);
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

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }
}
