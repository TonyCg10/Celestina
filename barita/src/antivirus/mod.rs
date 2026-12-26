//! Antivirus: ClamAV scans and quarantine as Calisto reports them (the scan and quarantine tabs):
//! the page's state, what it reads of the two areas, the clicks of the scan tab and the Resumen row.

mod calls;
mod dialogs;
mod page;
mod quarantine;
mod rows;
mod scan;

#[cfg(test)]
mod quarantine_tests;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;

use calisto_client::{
    proto::{
        AllowItem, EngineItem, EngineState, Item, Job as ScanJob, OverviewItem, QuarantineEntry,
        QuarantineItem, QuarantineState, ScanKind, ScanRunItem, ScansItem, WatchKind,
    },
    Action, ActionKind, Area, AreaState, AreaView, Link, ScanWhat, NEEDS_NEWER,
};
use celestina_app::{controls::segment_key, TickCx, UiEvent, View, ViewCx};
use celestina_ui::Key;

pub use calls::{Handled, Job, Outcome, PICK_SCAN, PICK_WATCH, UNDO};
use calls::{Inflight, Kind, Run, Undone};
pub use dialogs::{cancel_key, never_key, ok_key};
pub use page::board;

use crate::{
    clock::parse_iso,
    copy::{self, antivirus as words},
    source::Env,
    widgets::{id_of, visible, Scroller},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Scan,
    Quarantine,
}

/// The page's state.
#[derive(Debug, Default)]
pub struct Antivirus {
    tab: Tab,
    /// The list of what the quick scan reads is open.
    what_open: bool,
    scroll: Scroller,
    inflight: Option<Inflight>,
    /// What the notice's undo button takes back.
    undo: Option<(String, Undone)>,
    /// The quarantine entry picked in the list.
    selected: Option<String>,
    dialog: Option<dialogs::Restore>,
    next_tag: u64,
}

/// An area only while it is ready: what an unreadable one still holds is not shown.
fn ready(env: &Env, area: Area) -> Option<AreaView> {
    Some(env.source.area(area)).filter(|view| view.state == AreaState::Ready)
}

/// The single engine item of the `scans` area.
pub(crate) fn engine(env: &Env) -> Option<EngineItem> {
    let area = ready(env, Area::Scans)?;
    area.items.iter().find_map(|item| match item {
        Item::Scans(ScansItem::Engine(engine)) => Some(engine.clone()),
        _ => None,
    })
}

/// The finished jobs, newest first.
pub(crate) fn runs(env: &Env) -> Vec<ScanRunItem> {
    let mut runs: Vec<ScanRunItem> = ready(env, Area::Scans)
        .iter()
        .flat_map(|area| &area.items)
        .filter_map(|item| match item {
            Item::Scans(ScansItem::Run(run)) => Some(run.clone()),
            _ => None,
        })
        .collect();
    runs.sort_by(|a, b| b.at.cmp(&a.at).then(b.key.cmp(&a.key)));
    runs
}

/// The daily pass on hold: no job runs and its newest run was stopped with no complete pass after.
pub(crate) fn held_daily(env: &Env, engine: &EngineItem) -> Option<ScanRunItem> {
    if engine.job.is_some() {
        return None;
    }
    let run = runs(env)
        .into_iter()
        .find(|run| run.kind == ScanKind::Daily)?;
    let at = parse_iso(&run.at)?;
    let passed = engine
        .daily
        .last
        .as_deref()
        .and_then(parse_iso)
        .is_some_and(|last| last >= at);
    (run.stopped && !passed).then_some(run)
}

/// Every file of the quarantine area, newest first.
pub(crate) fn entries(env: &Env) -> Vec<QuarantineEntry> {
    let mut entries: Vec<QuarantineEntry> = ready(env, Area::Quarantine)
        .iter()
        .flat_map(|area| &area.items)
        .filter_map(|item| match item {
            Item::Quarantine(QuarantineItem::Entry(entry)) => Some(entry.clone()),
            _ => None,
        })
        .collect();
    entries.sort_by(|a, b| b.at.cmp(&a.at).then(b.key.cmp(&a.key)));
    entries
}

/// The quarantine entry `id`.
pub(crate) fn entry(env: &Env, id: &str) -> Option<QuarantineEntry> {
    entries(env).into_iter().find(|entry| entry.key == id)
}

/// The files still to be dealt with (`quarantined` or `held`), newest first.
pub(crate) fn pending(env: &Env) -> Vec<QuarantineEntry> {
    let mut entries = entries(env);
    entries.retain(|entry| {
        matches!(
            entry.state,
            QuarantineState::Quarantined | QuarantineState::Held
        )
    });
    entries
}

/// The exemptions, newest first.
pub(crate) fn exemptions(env: &Env) -> Vec<AllowItem> {
    let mut items: Vec<AllowItem> = ready(env, Area::Quarantine)
        .iter()
        .flat_map(|area| &area.items)
        .filter_map(|item| match item {
            Item::Quarantine(QuarantineItem::Allow(item)) => Some(item.clone()),
            _ => None,
        })
        .collect();
    items.sort_by(|a, b| b.at.cmp(&a.at).then(a.key.cmp(&b.key)));
    items
}

pub(crate) fn quarantine_readable(env: &Env) -> bool {
    ready(env, Area::Quarantine).is_some()
}

/// The tabs stay while the quarantine holds something, or may: it cannot be read.
pub(crate) fn keeps_tabs(env: &Env) -> bool {
    ready(env, Area::Quarantine).is_none_or(|area| !area.items.is_empty())
}

/// The folder of a path, written from `~`.
pub(crate) fn folder(path: &str) -> String {
    let shown = tilde(path);
    match shown.rsplit_once('/') {
        Some(("", _)) | None => "/".to_owned(),
        Some((folder, _)) => folder.to_owned(),
    }
}

/// A path under a home directory written from `~`.
pub(crate) fn tilde(path: &str) -> String {
    let Some(rest) = path.strip_prefix("/home/") else {
        return path.to_owned();
    };
    match rest.split_once('/') {
        Some((_, rest)) => format!("~/{rest}"),
        None => "~".to_owned(),
    }
}

/// The last component of a path.
pub(crate) fn name_of(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}

/// Local calendar days from `stamp` to now.
pub(crate) fn days_since(env: &Env, stamp: Option<&str>) -> Option<i64> {
    let at = parse_iso(stamp?)?;
    Some((env.zone.local_day(env.now()) - env.zone.local_day(at)).max(0))
}

/// The day (today, yesterday or a date) and time of `stamp`, worded.
pub(crate) fn when(env: &Env, stamp: &str) -> Option<String> {
    let at = parse_iso(stamp)?;
    let time = env.zone.time(at);
    Some(match days_since(env, Some(stamp))? {
        0 => words::today_at(&time),
        1 => words::yesterday_at(&time),
        _ => words::on_day_at(&env.zone.day(at), &time),
    })
}

/// The job's name, for its card and the stop notice.
pub(crate) fn job_title(job: &ScanJob) -> &'static str {
    match job.kind {
        ScanKind::Quick => words::QUICK,
        ScanKind::Daily => words::DAILY,
        ScanKind::Arrival => words::ARRIVAL,
        _ => words::RUNNING_PATH,
    }
}

/// Calisto stops what a person or the daily pass started; what arrives is looked at all the same.
pub(crate) fn stoppable(job: &ScanJob) -> bool {
    job.kind != ScanKind::Arrival
}

/// Calisto takes a scan now: none runs, or only what arrives, which the scan waits behind.
pub(crate) fn takes_scan(engine: &EngineItem) -> bool {
    engine.job.as_ref().is_none_or(|job| !stoppable(job))
}

/// The commands of the missing board or of the old-signature banner, for the clipboard.
fn copied(engine: &EngineItem) -> Handled {
    let copy = if engine.state == EngineState::Missing {
        (words::MISSING_COMMANDS.join("\n"), words::COMMANDS_COPIED)
    } else {
        (words::OLD_COMMAND.to_owned(), copy::states::COPIED)
    };
    Handled {
        copy: Some(copy),
        ..Handled::taken()
    }
}

/// The Resumen row.
pub(crate) struct SummaryRow {
    pub first: String,
    pub second: Option<String>,
    pub warn: bool,
}

/// `None` for a Calisto without antivirus: it has no row.
pub(crate) fn summary_row(env: &Env, overview: Option<&OverviewItem>) -> Option<SummaryRow> {
    let older = |area| env.source.area(area).reason.as_deref() == Some(NEEDS_NEWER);
    if older(Area::Scans) || older(Area::Quarantine) {
        return None;
    }
    let row = |first: &str, second: Option<String>, warn: bool| {
        Some(SummaryRow {
            first: first.to_owned(),
            second,
            warn,
        })
    };
    let Some(antivirus) = overview.and_then(|o| o.antivirus.as_ref()) else {
        return row(copy::summary::NOT_READ, None, false);
    };
    match antivirus.state {
        EngineState::Missing => {
            return row(
                words::STATUS_MISSING,
                Some(words::SUMMARY_WAITING.to_owned()),
                true,
            )
        }
        EngineState::Off => return row(words::STATUS_OFF, None, true),
        _ => {}
    }
    if let Some(entry) = pending(env).first() {
        let first = if entry.state == QuarantineState::Held {
            words::summary_held(&visible(&entry.name))
        } else {
            words::summary_in_quarantine(&visible(&entry.name))
        };
        return row(
            &first,
            Some(words::summary_signature(&visible(&entry.signature))),
            true,
        );
    }
    if antivirus.quarantined > 0 {
        return row(&words::in_quarantine(antivirus.quarantined), None, true);
    }
    if antivirus.state == EngineState::Unavailable {
        return row(words::FAIL_TITLE, None, true);
    }
    let first = if quarantine_readable(env) {
        words::SUMMARY_NOTHING
    } else {
        copy::summary::NOT_READ
    };
    let engine = engine(env);
    let second = engine.and_then(|engine| {
        if antivirus.old {
            let built = engine.signatures.built.as_deref();
            return days_since(env, built).map(words::signatures_of);
        }
        let last = engine.daily.last.as_deref();
        if antivirus.late {
            let at = parse_iso(last?)?;
            return Some(words::daily_pending(&env.zone.day(at)));
        }
        Some(match last {
            Some(stamp) => {
                let when = when(env, stamp)?;
                if days_since(env, Some(stamp))? < 2 {
                    words::summary_pass(&when)
                } else {
                    words::summary_pass_old(&when)
                }
            }
            None => words::SUMMARY_NO_PASS.to_owned(),
        })
    });
    row(first, second, antivirus.old)
}

impl Antivirus {
    pub fn new() -> Antivirus {
        Antivirus::default()
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn show(&mut self, tab: Tab) {
        if tab != self.tab {
            self.tab = tab;
            self.scroll = Scroller::default();
        }
    }

    /// The window left the page: its dialog goes.
    pub fn leave(&mut self) {
        self.dialog = None;
    }

    /// The files Calisto keeps in quarantine, without the ones it did not move.
    pub(crate) fn quarantined(env: &Env) -> u32 {
        let kept = pending(env)
            .iter()
            .filter(|entry| entry.state == QuarantineState::Quarantined)
            .count();
        u32::try_from(kept).unwrap_or(u32::MAX)
    }

    /// The number on the side list's item and on the quarantine tab: what waits for the person,
    /// set aside or not moved.
    pub fn count(env: &Env) -> u32 {
        u32::try_from(pending(env).len()).unwrap_or(u32::MAX)
    }

    /// The top bar's line after the title.
    pub fn status(&self, env: &Env) -> Option<String> {
        let engine = engine(env);
        match engine.as_ref().map(|engine| &engine.state) {
            Some(EngineState::Missing) => return Some(words::STATUS_MISSING.to_owned()),
            Some(EngineState::Off) => return Some(words::STATUS_OFF.to_owned()),
            _ => {}
        }
        if self.tab == Tab::Quarantine {
            return quarantine_readable(env).then(|| {
                let kept = Self::quarantined(env);
                words::waiting(kept, Self::count(env).saturating_sub(kept))
            });
        }
        let engine = engine?;
        // A paused job is scanning what just arrived, so it still reads as running.
        if engine.job.is_some() {
            return Some(words::STATUS_RUNNING.to_owned());
        }
        if held_daily(env, &engine).is_some() {
            return Some(words::STATUS_PAUSED.to_owned());
        }
        let folders = engine.watched.iter().filter(|w| w.exists).count();
        let today = days_since(env, engine.signatures.fetched.as_deref()) == Some(0);
        let days = if today && !engine.old {
            Some(0)
        } else {
            days_since(env, engine.signatures.built.as_deref())
        };
        Some(words::status_watching(
            u32::try_from(folders).unwrap_or(u32::MAX),
            days,
        ))
    }

    /// The key of the control that switches tabs.
    pub fn tabs_key() -> Key {
        Key::named("barita-av-tabs")
    }

    pub fn page_key() -> Key {
        Key::named("barita-av-page")
    }

    pub fn quick_key() -> Key {
        Key::named("barita-av-quick")
    }

    pub fn what_key() -> Key {
        Key::named("barita-av-what")
    }

    pub fn pick_key() -> Key {
        Key::named("barita-av-pick")
    }

    pub fn add_key() -> Key {
        Key::named("barita-av-add")
    }

    /// The × of an added folder.
    pub fn remove_key(path: &str) -> Key {
        Key::indexed("barita-av-remove", id_of(path))
    }

    pub fn stop_key() -> Key {
        Key::named("barita-av-stop")
    }

    pub fn resume_key() -> Key {
        Key::named("barita-av-resume")
    }

    pub fn retry_key() -> Key {
        Key::named("barita-av-retry")
    }

    pub fn run_now_key() -> Key {
        Key::named("barita-av-run-now")
    }

    /// The copy button of the banner or of the board for ClamAV not installed.
    pub fn copy_key() -> Key {
        Key::named("barita-av-copy")
    }

    /// No call waits and Calisto takes changes.
    pub(crate) fn free(&self, env: &Env) -> bool {
        self.inflight.is_none() && env.source.link() == Link::Ready
    }

    /// No call waits and Calisto hears a scan: also when it takes no changes.
    pub(crate) fn can_scan(&self, env: &Env) -> bool {
        self.inflight.is_none() && matches!(env.source.link(), Link::ReadOnly | Link::Ready)
    }

    pub(crate) fn can(&self, env: &Env, kind: &ActionKind) -> bool {
        self.free(env) && env.source.actions().contains(kind)
    }

    /// What an event does to the page.
    pub fn handle(&mut self, ev: &UiEvent, env: &Env) -> Handled {
        match ev {
            UiEvent::NoticeAction(id) if *id == UNDO => self.undo_last(env),
            UiEvent::Click(key) | UiEvent::Activate(key) if self.dialog.is_some() => {
                self.answer_dialog(*key, env)
            }
            UiEvent::Scroll(..) => Handled {
                taken: self.scroll.event(ev),
                ..Handled::default()
            },
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key, env),
            _ => Handled::default(),
        }
    }

    fn pressed(&mut self, key: Key, env: &Env) -> Handled {
        for (index, tab) in [Tab::Scan, Tab::Quarantine].into_iter().enumerate() {
            if key == segment_key(&Self::tabs_key(), index) {
                self.show(tab);
                return Handled::taken();
            }
        }
        // The board for ClamAV not installed stands over either tab.
        if key == Self::copy_key() {
            return self::engine(env).map_or_else(Handled::default, |engine| copied(&engine));
        }
        if self.tab == Tab::Quarantine {
            return self.quarantine_pressed(key, env);
        }
        if key == Self::what_key() {
            self.what_open = !self.what_open;
            return Handled::taken();
        }
        let Some(engine) = engine(env) else {
            return Handled::default();
        };
        let free = self.can_scan(env);
        let idle = free && takes_scan(&engine);
        if key == Self::quick_key() && idle {
            return self.scan(env, ScanWhat::Quick);
        }
        if key == Self::pick_key() && idle {
            return Handled {
                choose: Some(PICK_SCAN),
                ..Handled::taken()
            };
        }
        let resume = key == Self::resume_key() && free && held_daily(env, &engine).is_some();
        if resume || (idle && (key == Self::retry_key() || key == Self::run_now_key())) {
            return self.scan(env, ScanWhat::Daily);
        }
        if let (true, true, Some(job)) = (
            key == Self::stop_key(),
            free,
            engine.job.as_ref().filter(|job| stoppable(job)),
        ) {
            let said = words::stopped(job_title(job));
            return self.call(env, Kind::Stop, Run::Stop, Some(said));
        }
        if key == Self::add_key() && self.can(env, &ActionKind::ScanPathAdd) {
            return Handled {
                choose: Some(PICK_WATCH),
                ..Handled::taken()
            };
        }
        let removed = engine
            .watched
            .iter()
            .find(|w| w.kind == WatchKind::Added && Self::remove_key(&w.path) == key);
        if let Some(folder) = removed.filter(|_| self.can(env, &ActionKind::ScanPathRemove)) {
            let said = words::not_watching(name_of(&folder.path));
            let action = Action::ScanPathRemove {
                path: folder.path.clone(),
            };
            return self.call(env, Kind::Folder, Run::Act(action), Some(said));
        }
        Handled::default()
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.tick(Self::page_key(), cx);
    }

    /// The page's content, in the room beside the side list.
    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        page::view(self, env, cx)
    }

    /// The restore dialog over the window, if it is open.
    pub fn modal(&self, env: &Env, cx: &ViewCx<'_>) -> Option<View> {
        let can = self.can(env, &ActionKind::QuarantineRestore);
        self.dialog
            .as_ref()
            .map(|dialog| dialogs::view(dialog, env, can, cx))
    }
}
