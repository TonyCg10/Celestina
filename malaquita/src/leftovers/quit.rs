//! The page that removes an application: what it leaves behind with a checkbox each, what an
//! `AppImage` was handed, and how the removal ended.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use calisto_client::handed::HandedItem;
use calisto_client::profiles::PathMode;
use celestina_app::{
    controls::{button, ButtonKind},
    TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{chip, row as list_row, Cut, Lead, RowSpec, Tone};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Align, Justify, Key};
use malaquita_core::leftovers::{removal, shown, trash::Report, App, Identity, World};

use crate::{
    copy::{self, leftovers as words},
    dialogs::RemoveConfirm,
    jobs::{Job, Step},
    panel::run::RunMsg,
    section::Load,
    source::Source,
    widgets::{blank, column, id_of, label, note, plate, style, Scroller},
};

use super::{
    forget_unlisted, gather, keep_choices, listed, marked, marked_bytes, view::rows_card, Listed,
    Observing,
};

/// What is being removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct What {
    /// The name the title shows.
    pub name: String,
    pub targets: Vec<Identity>,
    /// The uninstall alone.
    pub job: Job,
    /// Packages that leave with it: `(name, bytes)`, the ones that need it first.
    pub also: Vec<(String, u64)>,
    /// How many of `also` need it.
    pub dependents: usize,
    pub freed: u64,
    /// An `AppImage`'s name and profile.
    pub appimage: Option<(String, String)>,
}

impl What {
    /// The packages the removal takes: the targets and everything that goes with them.
    pub fn leaving(&self) -> BTreeSet<String> {
        self.targets
            .iter()
            .filter_map(|target| match target {
                Identity::Package { name, .. } => Some(name.clone()),
                _ => None,
            })
            .chain(self.also.iter().map(|(name, _)| name.clone()))
            .collect()
    }

    /// A package's or a Flatpak app's removal.
    pub fn software(plan: RemoveConfirm) -> What {
        let targets = if plan.flatpak {
            vec![Identity::Flatpak { id: plan.id }]
        } else {
            std::iter::once(&plan.name)
                .chain(plan.dependents.iter().map(|(name, _)| name))
                .map(|name| Identity::Package {
                    name: name.clone(),
                    base: name.clone(),
                })
                .collect()
        };
        What {
            name: plan.name,
            targets,
            job: plan.job,
            dependents: plan.dependents.len(),
            also: plan.dependents.into_iter().chain(plan.deps).collect(),
            freed: plan.freed,
            appimage: None,
        }
    }
}

/// What the worker read.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub rows: Vec<Listed>,
    pub handed: Vec<HandedItem>,
    /// Calisto did not say what was handed over.
    pub handed_unread: bool,
    pub observing: Observing,
    pub home: PathBuf,
    /// Applications among the targets that have a desktop entry.
    pub apps: usize,
}

/// The installed applications `targets` name; one the machine does not list stands by its
/// identity alone.
pub fn apps_of(world: &World, targets: &[Identity]) -> Vec<App> {
    targets
        .iter()
        .map(|identity| {
            world
                .apps
                .iter()
                .find(|app| match (&app.identity, identity) {
                    (Identity::Package { name: a, .. }, Identity::Package { name: b, .. }) => {
                        a == b
                    }
                    (a, b) => a == b,
                })
                .cloned()
                .unwrap_or_else(|| match identity {
                    Identity::Package { name, base } => App::package(name, base),
                    Identity::Flatpak { id } => App::flatpak(id, id),
                    Identity::AppImage { name } => App::appimage(name, name),
                })
        })
        .collect()
}

/// Lists what `what` leaves behind; blocks.
pub fn read(source: &dyn Source, calisto: &dyn calisto_client::Source, what: &What) -> Listing {
    let mut gathered = gather(source, calisto);
    gathered.world.leaving = what.leaving();
    let targets = apps_of(&gathered.world, &what.targets);
    // A split package without a desktop entry is no application of its own.
    let apps = targets
        .iter()
        .filter(|app| !app.desktops.is_empty())
        .map(|app| app.display.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let found = removal(
        &gathered.world,
        &*source.disk(),
        &gathered.inventory,
        &targets,
    );
    let (handed, handed_unread) = match what.appimage.as_ref() {
        Some((_, profile)) => match calisto.handed(profile) {
            Ok(handed) => (handed.items, false),
            Err(error) => {
                eprintln!("malaquita: the handed files of {profile} were not read: {error}");
                (Vec::new(), true)
            }
        },
        None => (Vec::new(), false),
    };
    Listing {
        rows: listed(found),
        handed,
        handed_unread,
        observing: gathered.observing,
        home: gathered.world.home,
        apps,
    }
}

/// How the removal ended.
#[derive(Clone, Debug, Default)]
pub struct Ended {
    pub report: Report,
    pub withdraw_failed: bool,
    /// The permissions were taken back.
    pub withdrawn: bool,
}

#[derive(Debug)]
enum Phase {
    Choose,
    Running(u64),
    Done(Ended),
}

/// What a button of the page asks the window for.
#[derive(Debug)]
pub enum QuitEvent {
    Back,
    /// Runs the removal job; the page follows it.
    Run(Job),
    Reload,
    Restore(Vec<PathBuf>),
    /// Withdraws the permissions again, as a job of its own.
    RetryWithdraw(Job),
}

pub fn check_key(index: usize) -> Key {
    Key::indexed("malaquita-quit-check", index as u64)
}
pub fn cancel_key() -> Key {
    Key::named("malaquita-quit-cancel")
}
pub fn only_key() -> Key {
    Key::named("malaquita-quit-only")
}
pub fn remove_key() -> Key {
    Key::named("malaquita-quit-remove")
}
pub fn retry_key() -> Key {
    Key::named("malaquita-quit-retry")
}
pub fn restore_key() -> Key {
    Key::named("malaquita-quit-restore")
}
pub fn back_key() -> Key {
    Key::named("malaquita-quit-back")
}
fn scroll_key() -> Key {
    Key::named("malaquita-quit-scroll")
}

pub struct Quit {
    pub what: What,
    /// Which listing this page waits for.
    pub generation: u64,
    load: Load<Listing>,
    phase: Phase,
    /// What the running job has reported so far.
    heard: Ended,
    /// The job that withdraws the permissions again.
    retry: Option<u64>,
    /// What the person ticked, by folder; a new listing keeps it.
    choices: BTreeMap<PathBuf, bool>,
    /// Folders are being taken back.
    restoring: bool,
    /// The removal failed after the permissions were withdrawn.
    left_without_permissions: bool,
    scroller: Scroller,
}

impl Quit {
    pub fn new(what: What, generation: u64) -> Quit {
        Quit {
            what,
            generation,
            load: Load::Loading,
            phase: Phase::Choose,
            heard: Ended::default(),
            retry: None,
            choices: BTreeMap::new(),
            restoring: false,
            left_without_permissions: false,
            scroller: Scroller::default(),
        }
    }

    pub fn listing(&self) -> Option<&Listing> {
        self.load.ready()
    }

    pub fn loaded(&mut self, generation: u64, mut listing: Listing) {
        if generation == self.generation {
            forget_unlisted(&mut self.choices, &listing.rows);
            keep_choices(&mut listing.rows, &self.choices);
            self.load = Load::Ready(listing);
        }
    }

    /// Reads again; what was chosen stays.
    pub fn reload(&mut self, generation: u64) {
        self.generation = generation;
        self.load = Load::Loading;
    }

    /// The job `id` is this page's removal, or its second try at the permissions.
    pub fn started(&mut self, id: u64) {
        self.heard = Ended::default();
        self.left_without_permissions = false;
        if matches!(self.phase, Phase::Done(_)) {
            self.retry = Some(id);
        } else {
            self.phase = Phase::Running(id);
        }
    }

    /// Whether the job `id` answers to this page.
    fn follows(&self, id: u64) -> bool {
        matches!(self.phase, Phase::Running(at) if at == id) || self.retry == Some(id)
    }

    /// What a step of the job `id` did.
    pub fn report(&mut self, id: u64, msg: &RunMsg) {
        if !self.follows(id) {
            return;
        }
        match msg {
            RunMsg::Trashed(report) => self.heard.report = report.clone(),
            RunMsg::Withdrawn => self.heard.withdrawn = true,
            RunMsg::WithdrawFailed => self.heard.withdraw_failed = true,
            _ => {}
        }
    }

    /// The job `id` ended; a removal that did not work leaves the page as it was.
    pub fn finished(&mut self, id: u64, done: bool) {
        if !self.follows(id) {
            return;
        }
        let heard = std::mem::take(&mut self.heard);
        if self.retry.take().is_some() {
            if let Phase::Done(ended) = &mut self.phase {
                ended.withdraw_failed = heard.withdraw_failed || !done;
            }
        } else {
            self.phase = if done {
                Phase::Done(heard)
            } else {
                self.left_without_permissions = heard.withdrawn;
                Phase::Choose
            };
        }
    }

    pub fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Done(_))
    }

    /// The folders whose records are `infos` are back; the others can still be asked for.
    pub fn restored(&mut self, generation: u64, infos: &[PathBuf]) {
        if generation != self.generation {
            return;
        }
        self.restoring = false;
        if let Phase::Done(ended) = &mut self.phase {
            ended.report.moved.retain(|(_, info)| !infos.contains(info));
        }
    }

    pub fn title(&self) -> String {
        match self.load.ready() {
            Some(listing) if listing.apps > 1 => words::many_title(listing.apps),
            _ => words::remove_title(&self.what.name),
        }
    }

    pub fn status(&self) -> String {
        match &self.phase {
            Phase::Choose => words::CHOOSE,
            Phase::Running(_) => words::REMOVING,
            Phase::Done(ended)
                if ended.withdraw_failed
                    || !ended.report.failed.is_empty()
                    || !ended.report.partial.is_empty() =>
            {
                words::REMOVED_WITH_FAILURE
            }
            Phase::Done(_) => words::REMOVED,
        }
        .to_owned()
    }

    /// The removal, with the marked folders going to the Trash when `trash`.
    pub fn job(&self, trash: bool) -> Job {
        let mut job = self.what.job.clone();
        if let Some((_, profile)) = &self.what.appimage {
            job.steps.insert(0, Step::Withdraw(profile.clone()));
        }
        let paths = self
            .load
            .ready()
            .map(|listing| marked(&listing.rows))
            .unwrap_or_default();
        if trash && !paths.is_empty() {
            job.steps.push(Step::Trash {
                paths,
                leaving: self.what.leaving().into_iter().collect(),
                gone: self.what.appimage.as_ref().map(|(name, _)| name.clone()),
            });
        }
        job
    }

    pub fn event(&mut self, ev: &UiEvent) -> Option<QuitEvent> {
        let key = match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => *key,
            _ => {
                self.scroller.event(ev);
                return None;
            }
        };
        if key == cancel_key() || key == back_key() {
            return Some(QuitEvent::Back);
        }
        if key == restore_key() {
            let Phase::Done(ended) = &self.phase else {
                return None;
            };
            if self.restoring {
                return None;
            }
            self.restoring = true;
            let infos = ended.report.moved.iter().map(|(_, i)| i.clone()).collect();
            return Some(QuitEvent::Restore(infos));
        }
        if key == retry_key() {
            return match (&self.phase, &self.what.appimage) {
                (Phase::Done(_), Some((_, profile))) => Some(QuitEvent::RetryWithdraw(
                    Job::withdraw(&self.what.name, profile),
                )),
                (Phase::Done(_), None) => None,
                _ => Some(QuitEvent::Reload),
            };
        }
        if !matches!(self.phase, Phase::Choose) {
            return None;
        }
        if key == remove_key() || key == only_key() {
            self.load.ready()?;
            return Some(QuitEvent::Run(self.job(key == remove_key())));
        }
        let Load::Ready(listing) = &mut self.load else {
            return None;
        };
        for (at, row) in listing.rows.iter_mut().enumerate() {
            if key == check_key(at) && row.found.evidence.selectable() {
                row.marked = !row.marked;
                self.choices.insert(row.found.path.clone(), row.marked);
            }
        }
        None
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }

    pub fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let width = area.0;
        let col = column(Key::named("malaquita-quit-col"), width, cx.theme);
        let content = match (&self.phase, self.load.ready()) {
            (Phase::Done(ended), listing) => self.done(col, ended, listing, width, cx),
            (_, None) => {
                return blank(
                    "malaquita-quit-loading",
                    "package",
                    true,
                    words::LOADING_TITLE,
                    words::LOADING_TEXT,
                    None,
                    cx,
                )
            }
            (phase, Some(listing)) => self.choose(col, listing, phase, width, cx),
        };
        self.scroller.view(scroll_key(), content, area.1)
    }

    fn choose(
        &self,
        mut col: View,
        listing: &Listing,
        phase: &Phase,
        width: f32,
        cx: &ViewCx<'_>,
    ) -> View {
        let idle = matches!(phase, Phase::Choose);
        if self.left_without_permissions {
            col = col.child(failure_card(
                "malaquita-quit-not-removed",
                words::NOT_REMOVED,
                words::NOT_REMOVED_TEXT,
                None,
                width,
                cx,
            ));
        }
        if let Some(banner) = observing_banner(listing.observing, retry_key(), width, cx) {
            col = col.child(banner);
        }
        if listing.rows.is_empty() {
            col = col.child(text_card("malaquita-quit-empty", words::EMPTY, width, cx));
        } else {
            col = col
                .child(rows_card(
                    Key::named("malaquita-quit-rows"),
                    &listing.rows,
                    &listing.home,
                    Some(&check_key),
                    width,
                    cx,
                ))
                .child(note(
                    Key::named("malaquita-quit-hint"),
                    "info",
                    words::HINT,
                    width,
                    cx,
                ));
        }
        if self.what.appimage.is_some() {
            if listing.handed_unread {
                col = col.child(failure_card(
                    "malaquita-quit-handed-unread",
                    words::HANDED_UNREAD,
                    words::HANDED_UNREAD_TEXT,
                    Some(retry_key()),
                    width,
                    cx,
                ));
            }
            if !listing.handed.is_empty() {
                col = col
                    .child(label(
                        Key::named("malaquita-quit-handed-label"),
                        words::HANDED,
                        cx,
                    ))
                    .child(handed_card(&listing.handed, &listing.home, width, cx))
                    .child(note(
                        Key::named("malaquita-quit-handed-hint"),
                        "info",
                        words::HANDED_HINT,
                        width,
                        cx,
                    ));
            }
            col = col.child(note(
                Key::named("malaquita-quit-program"),
                "info",
                words::PROGRAM_GOES,
                width,
                cx,
            ));
        }
        if !self.what.also.is_empty() {
            col = col
                .child(label(
                    Key::named("malaquita-quit-also-label"),
                    words::ALSO_GOES,
                    cx,
                ))
                .child(also_card(&self.what, width, cx));
        }
        let count = marked(&listing.rows).len();
        let sum = view::text(
            Key::named("malaquita-quit-sum"),
            &words::sum(count, marked_bytes(&listing.rows)),
            style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                true,
                Role::TextLo,
            ),
        )
        .elide()
        .grow()
        .min_width(0.0);
        // A running removal is left, not cancelled: the panel has its own «Cancelar».
        if !idle {
            return col.child(
                view::row(Key::named("malaquita-quit-running-foot"))
                    .justify(Justify::End)
                    .child(button(
                        cancel_key(),
                        words::BACK,
                        ButtonKind::Normal,
                        true,
                        cx,
                    )),
            );
        }
        let mut foot = view::row(Key::named("malaquita-quit-foot"))
            .gap(cx.theme.spacing.sm)
            .align(Align::Center)
            .wrap_items()
            .child(sum)
            .child(button(
                cancel_key(),
                words::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ));
        if count > 0 {
            foot = foot.child(button(
                only_key(),
                words::ONLY_APP,
                ButtonKind::Normal,
                idle,
                cx,
            ));
        }
        let verb = if count > 0 {
            words::REMOVE_AND_TRASH
        } else {
            words::REMOVE
        };
        col.child(foot.child(button(remove_key(), verb, ButtonKind::Main, idle, cx)))
    }

    fn done(
        &self,
        mut col: View,
        ended: &Ended,
        listing: Option<&Listing>,
        width: f32,
        cx: &ViewCx<'_>,
    ) -> View {
        let home = listing.map(|l| l.home.clone()).unwrap_or_default();
        let moved = ended.report.moved.len();
        for (at, path) in ended.report.partial.iter().enumerate() {
            col = col.child(failure_card(
                &format!("malaquita-quit-partial{at}"),
                &words::partly_moved(&home, path),
                words::PARTIAL_TEXT,
                None,
                width,
                cx,
            ));
        }
        if ended.withdraw_failed {
            col = col.child(failure_card(
                "malaquita-quit-withdraw",
                words::WITHDRAW_FAILED,
                words::WITHDRAW_FAILED_TEXT,
                Some(retry_key()),
                width,
                cx,
            ));
        }
        for (at, (path, _)) in ended.report.failed.iter().enumerate() {
            col = col.child(failure_card(
                &format!("malaquita-quit-failed{at}"),
                &words::move_failed(&home, path),
                words::MOVE_FAILED_TEXT,
                None,
                width,
                cx,
            ));
        }
        let text = if self.what.appimage.is_some() {
            words::done_appimage(&self.what.name, moved, !ended.withdraw_failed)
        } else {
            words::done(&self.what.name, moved)
        };
        col = col.child(note(
            Key::named("malaquita-quit-done"),
            "info",
            &text,
            width,
            cx,
        ));
        let (key, verb) = if moved > 0 {
            (restore_key(), words::RESTORE)
        } else {
            (back_key(), words::BACK)
        };
        col.child(
            view::row(Key::named("malaquita-quit-done-foot"))
                .justify(Justify::End)
                .child(button(key, verb, ButtonKind::Normal, !self.restoring, cx)),
        )
    }
}

/// «Calisto no responde», when the inventory is not being written.
pub fn observing_banner(
    observing: Observing,
    retry: Key,
    width: f32,
    cx: &ViewCx<'_>,
) -> Option<View> {
    let (title, text) = match observing {
        Observing::Yes => return None,
        Observing::Down => (words::CALISTO_DOWN, words::CALISTO_DOWN_TEXT),
        Observing::Kept => (words::CALISTO_DOWN, words::CALISTO_KEPT_TEXT),
        Observing::Quiet => (words::CALISTO_QUIET, words::CALISTO_QUIET_TEXT),
    };
    Some(failure_card(
        "malaquita-quit-calisto",
        title,
        text,
        Some(retry),
        width,
        cx,
    ))
}

/// A card that says what failed, with «Reintentar» when `retry`.
pub fn failure_card(
    key: &str,
    title: &str,
    text: &str,
    retry: Option<Key>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let seed = id_of(key);
    let spec = RowSpec {
        lead: Lead::Icon("circle-alert"),
        title,
        detail: Some(text),
        detail_cut: Cut::Wrap,
        selected: false,
        enabled: true,
        trailing: retry
            .map(|retry| button(retry, words::RETRY, ButtonKind::Normal, true, cx).shrink(0.0))
            .into_iter()
            .collect(),
    };
    let mut row = list_row(Key::indexed("malaquita-failure", seed), spec, cx).width(inner);
    row.interactive = false;
    row.focusable = false;
    plate(
        Key::indexed("malaquita-failure-card", seed),
        vec![row],
        width,
        cx,
    )
}

fn text_card(key: &str, text: &str, width: f32, cx: &ViewCx<'_>) -> View {
    let line = view::text(
        Key::indexed("malaquita-quit-text", id_of(key)),
        text,
        style(
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            false,
            Role::TextLo,
        ),
    )
    .wrap();
    plate(
        Key::indexed("malaquita-quit-text-card", id_of(key)),
        vec![
            view::col(Key::indexed("malaquita-quit-text-pad", id_of(key)))
                .padding_xy(cx.theme.spacing.md, cx.theme.spacing.sm)
                .child(line),
        ],
        width,
        cx,
    )
}

/// The files the person handed over: listed, never offered.
fn handed_card(items: &[HandedItem], home: &Path, width: f32, cx: &ViewCx<'_>) -> View {
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let rows = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let path = shown(home, Path::new(&item.path));
            let kind = words::handed_kind(
                item.kind == calisto_client::handed::HandedKind::Folder,
                item.mode == PathMode::Rw,
            );
            let spec = RowSpec {
                lead: Lead::None,
                title: &path,
                detail: Some(kind),
                detail_cut: Cut::End,
                selected: false,
                enabled: true,
                trailing: vec![chip(
                    Key::indexed("malaquita-handed-chip", at as u64),
                    words::DOCUMENTS_CHIP,
                    Tone::Warn,
                    cx,
                )],
            };
            let mut row =
                list_row(Key::indexed("malaquita-handed", at as u64), spec, cx).width(inner);
            row.interactive = false;
            row.focusable = false;
            row
        })
        .collect();
    plate(Key::named("malaquita-quit-handed"), rows, width, cx)
}

/// The packages that leave with the one removed, and what it all frees.
fn also_card(what: &What, width: f32, cx: &ViewCx<'_>) -> View {
    const MOST: usize = 12;
    let also = &what.also;
    let theme = cx.theme;
    let text = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let small = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    let mut col = view::col(Key::named("malaquita-quit-also-lines"))
        .padding_xy(theme.spacing.md, theme.spacing.sm);
    for (at, (name, bytes)) in also.iter().take(MOST).enumerate() {
        col = col.child(
            view::row(Key::indexed("malaquita-quit-also-line", at as u64))
                .gap(theme.spacing.md)
                .child(
                    view::text(
                        Key::indexed("malaquita-quit-also-name", at as u64),
                        name,
                        text,
                    )
                    .elide()
                    .grow()
                    .min_width(0.0),
                )
                .child(
                    view::text(
                        Key::indexed("malaquita-quit-also-size", at as u64),
                        &copy::size::binary(*bytes),
                        small,
                    )
                    .shrink(0.0),
                ),
        );
    }
    if also.len() > MOST {
        col = col.child(view::text(
            Key::named("malaquita-quit-also-more"),
            &copy::card::and_more(also.len() - MOST),
            small,
        ));
    }
    let mut why = Vec::new();
    if what.dependents > 0 {
        why.push(copy::dialog::remove_dependents(what.dependents));
    }
    if also.len() > what.dependents {
        why.push(copy::dialog::REMOVE_DEPS.to_owned());
    }
    if what.freed > 0 {
        why.push(copy::dialog::frees(what.freed));
    }
    for (at, line) in why.iter().enumerate() {
        col = col.child(
            view::text(
                Key::indexed("malaquita-quit-also-why", at as u64),
                line,
                small,
            )
            .wrap(),
        );
    }
    plate(Key::named("malaquita-quit-also"), vec![col], width, cx)
}
