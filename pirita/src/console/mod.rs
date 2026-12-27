//! Console mode: the fullscreen 7A shelf (tabs, tile row, focused game, primary action, cards).
//! Pure state and actions here; it runs nothing, the window acts on [`ConsoleAction`].

pub(crate) mod nav;
#[cfg(test)]
mod tests;
mod view;

use std::path::Path;

use pirita_core::ProgramId;
use pirita_io::library::{Library, ProgramRef};
use pirita_io::pad::PadEvent;

pub use nav::{Clock, Console, Tab};
pub use view::{metrics, root_key, view, ConsoleMetrics};

use crate::app::state::{Activity, Live};

/// What a press asks of the window; the console never acts itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleAction {
    Play(ProgramId),
    Resume(ProgramId),
    GoToGame(ProgramId),
    Options(ProgramId),
    CloseGame(ProgramId),
    /// Leave console mode for the window.
    Manage,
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

/// The primary button's action for a program, from whether its game lives.
pub fn primary_action(activity: &Activity, id: &ProgramId) -> ConsoleAction {
    match activity.live_of(id) {
        Some(Live::Paused) => ConsoleAction::Resume(id.clone()),
        Some(Live::Running) => ConsoleAction::GoToGame(id.clone()),
        None => ConsoleAction::Play(id.clone()),
    }
}

/// The secondary button's action: close a living game, else its options.
pub fn secondary_action(activity: &Activity, id: &ProgramId) -> ConsoleAction {
    match activity.live_of(id) {
        Some(_) => ConsoleAction::CloseGame(id.clone()),
        None => ConsoleAction::Options(id.clone()),
    }
}

/// The programs a tab lists, in the order the row shows them: by name, by
/// last session (newest first, never-played left out), or grouped by bottle
/// (named bottles by name, then the loose programs). The game paused last
/// comes before all of them.
pub fn shelf<'a>(library: &'a Library, activity: &Activity, tab: Tab) -> Vec<ProgramRef<'a>> {
    let by_name = |a: &ProgramRef<'_>, b: &ProgramRef<'_>| {
        a.program
            .name
            .to_lowercase()
            .cmp(&b.program.name.to_lowercase())
    };
    let mut shown = match tab {
        Tab::Games => {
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
