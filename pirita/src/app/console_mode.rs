//! The window in console mode: entering and leaving fullscreen, the gamepad
//! reader while it shows, the clock, and what the console's actions do.

use std::{sync::Arc, thread, time::Duration};

use celestina_app::{AppCx, UiEvent};
use pirita_core::{Edit, ListSection, ProgramId};
use pirita_io::{covers::CoverJob, library::Library, steamgriddb::SgdbError};

use super::{now, program::Downgrade, Message, Pirita};
use pirita_console::{
    self as console, clock_at, panel::Warning, Clock, Console, ConsoleAction, Follow,
};

use crate::run::{
    centre::day_start,
    state::{self as live, Ask},
};
use pirita_io::pad;

/// How often the clock and the running games are read again while the
/// console shows.
const CLOCK_PERIOD: Duration = Duration::from_secs(15);

/// How often the game the console waits on is looked at: it resumes by
/// Guide or a bind, without a word to the window.
const PAUSED_PERIOD: Duration = Duration::from_millis(500);

/// The paused game the console waits on.
pub(super) struct Awaiting {
    id: ProgramId,
    /// The person asked to resume it here.
    asked: bool,
    /// Dropping it ends the worker that reads for it.
    _reader: Arc<()>,
}

impl Pirita {
    pub fn in_console(&self) -> bool {
        self.console.is_some()
    }

    /// The person asked for console mode: it also takes the focus.
    pub(super) fn enter_console(&mut self, cx: &mut AppCx<'_>) {
        self.show_console(cx);
        self.summon(cx);
    }

    pub(super) fn show_console(&mut self, cx: &mut AppCx<'_>) {
        let shown = self.tray.visibility.entered_console();
        self.apply_move(shown, cx);
        self.focused = true;
        self.renaming = None;
        if self.console.is_none() {
            self.console = Some(Console::new(self.clock));
        }
        self.start_pad();
        // Entering again shows the paused game again.
        self.awaiting = None;
        self.read_activity();
        if self.hide_search() {
            cx.set_field_text(super::SEARCH_FIELD, "");
        }
        cx.set_fullscreen(true);
        cx.focus(console::root_key());
        cx.redraw();
    }

    /// Starts the gamepad's reader, which lives as long as the process;
    /// [`Pirita::aim_pad`] says when it reads.
    pub(super) fn start_pad(&mut self) {
        if self.pad.is_some() {
            return;
        }
        if let Some(delivery) = self.posts.delivery() {
            self.pad = Some(pad::spawn(move |kind, event| {
                delivery(Message::Pad(kind, event))
            }));
        }
    }

    /// Reads the gamepad only while [`Pirita::console_pad`] would answer it: a
    /// game being played never pays for a second reader.
    pub(super) fn aim_pad(&self) {
        if let Some(pad) = &self.pad {
            pad.listen(self.wants_pad());
        }
    }

    pub(super) fn wants_pad(&self) -> bool {
        let front = self.focused && !self.tray.visibility.hidden();
        front || (self.in_console() && !self.activity.any_live())
    }

    /// Console mode ends; `stay` when the person left it for the window,
    /// which then does not hide again.
    pub(super) fn leave_console(&mut self, stay: bool, cx: &mut AppCx<'_>) {
        // The layer over a game may have written choices meanwhile: a later
        // save of this window must not carry what it read before.
        self.reload();
        self.close_console(cx);
        let asked = self.tray.visibility.left_console(stay);
        self.apply_move(asked, cx);
    }

    pub(super) fn close_console(&mut self, cx: &mut AppCx<'_>) {
        self.console = None;
        self.awaiting = None;
        cx.set_fullscreen(false);
        cx.redraw();
    }

    /// Shows the game paused last, and leaves once it runs again.
    pub(super) fn follow_console(&mut self, cx: &mut AppCx<'_>) {
        if !self.in_console() {
            return;
        }
        let awaiting = self.awaiting.as_ref();
        match console::follow_paused(
            awaiting.map(|waiting| &waiting.id),
            awaiting.is_some_and(|waiting| waiting.asked),
            &self.activity,
        ) {
            Follow::Leave => self.leave_console(false, cx),
            Follow::Show(id) => {
                if let Some(console) = self.console.as_mut() {
                    console.show_first();
                }
                self.await_resume(id, false);
                cx.redraw();
            }
            Follow::Keep => {}
            Follow::Forget => self.awaiting = None,
        }
    }

    /// Waits on `id`, reading on a worker until it is no longer paused.
    fn await_resume(&mut self, id: ProgramId, asked: bool) {
        let reader = Arc::new(());
        let waiting = Arc::downgrade(&reader);
        self.awaiting = Some(Awaiting {
            id: id.clone(),
            asked,
            _reader: reader,
        });
        let source = Arc::clone(&self.source);
        self.spawn("pirita-paused", move |post| {
            while waiting.upgrade().is_some() {
                thread::sleep(PAUSED_PERIOD);
                if !source.is_paused(&id) {
                    post(Message::Activity(source.read()));
                    return;
                }
            }
        });
    }

    /// Starts the worker that posts the time of day; it ends with the loop.
    pub(super) fn start_clock(&self) {
        self.spawn("pirita-clock", |post| loop {
            let now = now();
            if !post(Message::Clock(clock_at(now, day_start(now)))) {
                return;
            }
            std::thread::sleep(CLOCK_PERIOD);
        });
    }

    pub(super) fn console_clock(&mut self, clock: Clock) {
        self.clock = clock;
        if let Some(console) = self.console.as_mut() {
            console.set_clock(clock);
            self.read_activity();
        }
    }

    /// A window event while the console shows; true when it took it.
    pub(super) fn console_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let (library, activity) = (&self.library, &self.activity);
        let Some(console) = self.console.as_mut() else {
            return false;
        };
        if console::keys_or_pointer(ev) && self.last_input.note(pad::InputDevice::Keys) {
            cx.redraw();
        }
        let Some(action) = console.on_event(ev, library, activity) else {
            return false;
        };
        self.console_act(action, cx);
        true
    }

    pub(super) fn console_pad(
        &mut self,
        kind: pad::PadKind,
        event: pad::PadEvent,
        cx: &mut AppCx<'_>,
    ) {
        if !self.in_console() {
            // A window hidden by hand is never told it lost the focus.
            let focused = self.focused && !self.tray.visibility.hidden();
            if console::opens_console(event, focused, &self.activity) {
                self.last_input.note(pad::InputDevice::Pad(kind));
                self.enter_console(cx);
            }
            return;
        }
        // A press aimed at a running game must not launch another one; with no
        // game left the pad works even if the compositor kept focus elsewhere.
        if (!self.focused || self.tray.visibility.hidden()) && self.activity.any_live() {
            return;
        }
        // One press, one action: while the layer is up the pad is its own.
        if self.activity.any_live()
            && celestina_core::xdg::runtime_dir().is_ok_and(|runtime| crate::over::is_up(&runtime))
        {
            return;
        }
        if self.last_input.note(pad::InputDevice::Pad(kind)) {
            cx.redraw();
        }
        let (library, activity) = (&self.library, &self.activity);
        if let Some(console) = self.console.as_mut() {
            let action = console.on_pad(event, library, activity);
            self.console_act(action, cx);
        }
    }

    fn console_act(&mut self, action: Option<ConsoleAction>, cx: &mut AppCx<'_>) {
        match action {
            None => {}
            Some(ConsoleAction::Play(id)) => self.play(&id),
            Some(ConsoleAction::PlayWithoutScript(id)) => self.play_without_script(&id),
            Some(ConsoleAction::Resume(id)) => {
                self.await_resume(id.clone(), true);
                self.ask_watcher(id, Ask::Resume);
            }
            Some(ConsoleAction::CloseGame(id)) => self.ask_watcher(id, Ask::Close),
            // Raising the game's window needs its id, which only the watcher
            // of a paused game holds: leaving console mode uncovers it.
            Some(ConsoleAction::GoToGame(_)) => self.leave_console(false, cx),
            Some(ConsoleAction::Manage) => self.leave_console(true, cx),
            // Only the layer over a game asks for it.
            Some(ConsoleAction::KeepPlaying | ConsoleAction::Wait) => {}
            Some(ConsoleAction::Options(_)) => {
                let runners = self.runners.iter().map(|r| r.id.clone()).collect();
                if let Some(console) = self.console.as_mut() {
                    console.offer_runners(runners);
                }
            }
            Some(ConsoleAction::Window(id)) => {
                self.leave_console(true, cx);
                self.jump_to_program(id, cx);
            }
            Some(ConsoleAction::ChooseRunner(id, runner)) => self.choose_runner(&id, runner),
            Some(ConsoleAction::SetHidden(id, hidden)) => {
                self.edit_program(&id, Edit::Hidden(ListSection::Console, hidden));
            }
            Some(ConsoleAction::MakeLoose(id, runner)) => {
                let base = self
                    .library
                    .program(&id)
                    .filter(|found| !found.entry.is_loose())
                    .map(|found| found.entry.file.bottle.base.runner.clone());
                if let Some(base) = base {
                    self.make_loose(runner.unwrap_or(base), &id);
                }
            }
            Some(ConsoleAction::SearchCover(id)) => self.console_search_cover(&id),
            Some(ConsoleAction::UseCover(program, grid)) => {
                self.cover_send(CoverJob::Use { program, grid });
            }
        }
        cx.redraw();
    }

    fn console_search_cover(&mut self, id: &ProgramId) {
        let Some(name) = self.library.program(id).map(|p| p.program.name.clone()) else {
            return;
        };
        let Some(console) = self.console.as_mut() else {
            return;
        };
        let Some(seq) = console.start_cover_search(id, &name) else {
            return;
        };
        let job = CoverJob::Search {
            program: id.clone(),
            term: name,
            seq,
        };
        if !self.cover_send(job) {
            if let Some(search) = self.console.as_mut().and_then(|c| c.cover_search_mut()) {
                search.failed(&SgdbError::Offline);
            }
        }
    }

    /// The Menu key.
    pub(super) fn console_menu(&mut self, cx: &mut AppCx<'_>) {
        if self.last_input.note(pad::InputDevice::Keys) {
            cx.redraw();
        }
        let (library, activity) = (&self.library, &self.activity);
        if let Some(console) = self.console.as_mut() {
            let action = console.on_key(console::nav::KEY_MENU, library, activity);
            self.console_act(action, cx);
        }
    }

    /// Shows the downgrade warning in console mode's panel; false when the
    /// panel is not on this program.
    pub(super) fn console_warns(&mut self, id: &ProgramId, warning: &Downgrade) -> bool {
        let Some(warning) = panel_warning(&self.library, id, warning) else {
            return false;
        };
        let Some(console) = self
            .console
            .as_mut()
            .filter(|c| c.panel().is_some_and(|panel| panel.program == *id))
        else {
            return false;
        };
        console.warn_runner(id, warning);
        true
    }

    pub(super) fn ask_watcher(&self, id: ProgramId, ask: Ask) {
        self.spawn("pirita-ask", move |_| ask_watcher(&id, ask));
    }
}

/// What console mode's panel says of `warning`, raised for `id`.
pub(crate) fn panel_warning(
    library: &Library,
    id: &ProgramId,
    warning: &Downgrade,
) -> Option<Warning> {
    let found = library.program(id)?;
    Some(Warning {
        runner: warning.chosen.clone(),
        chosen_wine: warning.chosen_wine.text().to_owned(),
        last_wine: warning.last_wine.text().to_owned(),
        place: found.entry.name().to_owned(),
        others: found.entry.file.programs.len().saturating_sub(1),
    })
}

/// Leaves `ask` for the watcher of `id`; blocks, so not for a UI thread.
pub(crate) fn ask_watcher(id: &ProgramId, ask: Ask) {
    let runtime = match celestina_core::xdg::runtime_dir() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("pirita: no runtime folder: {error}");
            return;
        }
    };
    if let Err(error) = live::request(&runtime, id, ask) {
        eprintln!("pirita: cannot reach the game's watcher: {error}");
    }
}
