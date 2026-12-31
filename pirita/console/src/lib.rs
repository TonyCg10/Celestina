//! Console mode: the fullscreen 7A shelf (tabs, tile row, focused game, primary action, cards).
//! Pure state and actions here; it runs nothing, its host acts on [`ConsoleAction`].
#![forbid(unsafe_code)]

pub mod copy;
pub mod cover_search;
pub mod covers;
pub mod nav;
pub mod panel;
mod panel_view;
#[cfg(test)]
mod tests;
pub mod ui;
mod view;

use celestina_ui::UiEvent;
use std::path::Path;

use pirita_core::activity::{Activity, Failure, Listing, Live, ScriptMoment};
use pirita_core::{ListSection, ProgramId, RunnerId};
use pirita_io::library::{Library, ProgramRef};
use pirita_io::pad::PadEvent;
use pirita_io::steamgriddb::Grid;

pub use nav::{clock_at, keysym_of, Clock, Console, Tab};
pub use view::{metrics, options_key, root_key, show_hidden_key, veil_key, view, ConsoleMetrics};

/// What a press asks of the window; the console never acts itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleAction {
    Play(ProgramId),
    /// A start that skips the before script that just failed.
    PlayWithoutScript(ProgramId),
    Resume(ProgramId),
    GoToGame(ProgramId),
    /// The options panel opened: the host offers it the runners.
    Options(ProgramId),
    /// The program's page in the window, from the panel.
    Window(ProgramId),
    ChooseRunner(ProgramId, RunnerId),
    /// Out of the lists (`true`) or back in them.
    SetHidden(ProgramId, bool),
    /// A copy of its own, with this runner or else the environment's.
    MakeLoose(ProgramId, Option<RunnerId>),
    SearchCover(ProgramId),
    UseCover(ProgramId, Grid),
    CloseGame(ProgramId),
    /// Leave console mode for the window.
    Manage,
    /// Over a game: go back to it and take the layer away.
    KeepPlaying,
    /// The game is opening: the primary button waits.
    Wait,
}

/// What the console does about the paused game it waits on, given the
/// activity just read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Follow {
    /// It runs again: the console leaves.
    Leave,
    /// Another game is the one paused last: show it first and wait on it.
    Show(ProgramId),
    Keep,
    /// Nothing paused to wait on.
    Forget,
}

/// `asked` says the person asked to resume `awaiting`: until it runs, the
/// console waits on that one, whichever was paused last.
pub fn follow_paused(awaiting: Option<&ProgramId>, asked: bool, activity: &Activity) -> Follow {
    match awaiting.and_then(|id| activity.live_of(id)) {
        Some(Live::Running) => return Follow::Leave,
        Some(Live::Paused) if asked => return Follow::Keep,
        _ => {}
    }
    match activity.paused_last() {
        Some(id) if awaiting != Some(id) => Follow::Show(id.clone()),
        Some(_) => Follow::Keep,
        None => Follow::Forget,
    }
}

/// Whether a pad press on the window, console closed, opens console mode: PS
/// on the focused window with no game live (a live game's watcher owns PS).
pub fn opens_console(event: PadEvent, focused: bool, activity: &Activity) -> bool {
    event == PadEvent::Guide && focused && !activity.any_live()
}

/// Whether an event says the person is on the keyboard or the mouse, whose
/// hints are the keys'. A pointer moving onto something counts.
pub fn keys_or_pointer(ev: &UiEvent) -> bool {
    matches!(
        ev,
        UiEvent::Key(..)
            | UiEvent::Escape
            | UiEvent::Click(_)
            | UiEvent::Activate(_)
            | UiEvent::MiddleClick(_)
            | UiEvent::Scroll(..)
            | UiEvent::HoverChanged(_, true)
    )
}

/// The words of a live game's state, on tiles, lines and buttons.
pub fn live_words(live: Live) -> &'static str {
    match live {
        Live::Starting => copy::STARTING,
        Live::Paused => copy::PAUSED,
        Live::Running => copy::PLAYING,
    }
}

/// The primary button's action for a program, from whether its game lives.
pub fn primary_action(activity: &Activity, id: &ProgramId) -> ConsoleAction {
    match activity.live_of(id) {
        Some(Live::Starting) => ConsoleAction::Wait,
        Some(Live::Paused) => ConsoleAction::Resume(id.clone()),
        Some(Live::Running) => ConsoleAction::GoToGame(id.clone()),
        None if before_script_failed(activity, id) => ConsoleAction::PlayWithoutScript(id.clone()),
        None => ConsoleAction::Play(id.clone()),
    }
}

/// Whether the last start of `id` was stopped by its before script.
pub fn before_script_failed(activity: &Activity, id: &ProgramId) -> bool {
    matches!(
        activity.failure_of(id),
        Some(Failure::Script(ScriptMoment::Before, _))
    )
}

/// The secondary button's action: close a living game, else its options.
pub fn secondary_action(activity: &Activity, id: &ProgramId) -> ConsoleAction {
    match activity.live_of(id) {
        Some(_) => ConsoleAction::CloseGame(id.clone()),
        None => ConsoleAction::Options(id.clone()),
    }
}

/// How many programs console mode hides, when it hides them all.
pub fn all_hidden(library: &Library, activity: &Activity) -> Option<usize> {
    let programs = library.programs();
    activity.all_hidden(programs.iter().map(|p| p.program), ListSection::Console)
}

/// The programs a tab lists, in the order the row shows them: by name, by
/// last session (newest first, never-played left out), or grouped by bottle
/// (named bottles by name, then the loose programs). The game paused last
/// comes before all of them. A hidden program is only in its own tab,
/// except while its game lives ([`Activity::lists`]).
pub fn shelf<'a>(library: &'a Library, activity: &Activity, tab: Tab) -> Vec<ProgramRef<'a>> {
    let by_name = |a: &ProgramRef<'_>, b: &ProgramRef<'_>| {
        a.program
            .name
            .to_lowercase()
            .cmp(&b.program.name.to_lowercase())
    };
    let mut shown = match tab {
        Tab::Games | Tab::Hidden => {
            let mut all = library.programs();
            all.sort_by(by_name);
            all
        }
        Tab::Recent => {
            let mut all = library.programs();
            all.retain(|p| activity.totals_of(&p.program.id).last_unix.is_some());
            all.sort_by_key(|p| std::cmp::Reverse(activity.totals_of(&p.program.id).last_unix));
            all
        }
        Tab::Bottles => {
            let mut all = Vec::new();
            for bottle in library.bottles() {
                let mut group = library.programs_of(&bottle.file.bottle.slug);
                group.sort_by(by_name);
                all.extend(group);
            }
            let mut loose = library.loose_programs();
            loose.sort_by(by_name);
            all.extend(loose);
            all
        }
    };
    let listing = match tab {
        Tab::Hidden => Listing::Hidden,
        _ => Listing::Visible,
    };
    shown.retain(|p| activity.lists(p.program, ListSection::Console, listing));
    if let Some(at) = activity
        .paused_last()
        .and_then(|id| shown.iter().position(|p| p.program.id == *id))
    {
        let paused = shown.remove(at);
        shown.insert(0, paused);
    }
    shown
}

/// The picture of a program's cover, once a loader can draw it; the row, the
/// big art and the background all ask here.
pub fn cover_of<'a>(program: &'a ProgramRef<'_>) -> Option<&'a Path> {
    program.program.cover.as_deref()
}

/// The seconds in a day: the unit `days_ago` counts.
const DAY: u64 = 86_400;

/// When `last` was, as a person says it, `now` being seconds since the epoch.
pub fn when(now: u64, last: Option<u64>) -> Option<String> {
    last.map(|last| copy::days_ago(now.saturating_sub(last) / DAY))
}
