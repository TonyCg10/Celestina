//! The window in console mode: entering and leaving fullscreen, the gamepad
//! reader while it shows, the clock, and what the console's actions do.

use std::{sync::Arc, thread, time::Duration};

use celestina_app::{AppCx, UiEvent};
use celestina_ui::ListKey;
use pirita_core::ProgramId;

use super::{nav::Page, now, Message, Pirita};
use crate::{
    console::{
        self,
        nav::{KEY_DOWN, KEY_ESCAPE, KEY_LEFT, KEY_RETURN, KEY_RIGHT, KEY_UP},
        Clock, Console, ConsoleAction, Follow,
    },
    run::{
        centre::day_start,
        state::{self as live, Ask},
    },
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

/// The local time of day at `now`, from the second the day began.
pub fn clock_at(now: u64, day_start: u64) -> Clock {
    let since = now.saturating_sub(day_start) % 86_400;
    Clock {
        hour: u8::try_from(since / 3600).unwrap_or(0),
        minute: u8::try_from(since % 3600 / 60).unwrap_or(0),
    }
}

/// The console key an event stands for, if any.
pub fn keysym_of(ev: &UiEvent) -> Option<u32> {
    match ev {
        UiEvent::Key(_, ListKey::Left, _) => Some(KEY_LEFT),
        UiEvent::Key(_, ListKey::Right, _) => Some(KEY_RIGHT),
        UiEvent::Key(_, ListKey::Up, _) => Some(KEY_UP),
        UiEvent::Key(_, ListKey::Down, _) => Some(KEY_DOWN),
        UiEvent::Escape => Some(KEY_ESCAPE),
        UiEvent::Activate(key) if *key == console::root_key() => Some(KEY_RETURN),
        _ => None,
    }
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

    /// Reads the gamepad for as long as the window's process lives.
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

    /// Console mode ends; `stay` when the person left it for the window,
    /// which then does not hide again.
    pub(super) fn leave_console(&mut self, stay: bool, cx: &mut AppCx<'_>) {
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
        let keys = matches!(
            ev,
            UiEvent::Key(..) | UiEvent::Escape | UiEvent::Click(_) | UiEvent::Activate(_)
        );
        if keys && self.last_input.note(pad::InputDevice::Keys) {
            cx.redraw();
        }
        let action = match (keysym_of(ev), ev) {
            (Some(keysym), _) => console.on_key(keysym, library, activity),
            (None, UiEvent::Click(key) | UiEvent::Activate(key)) => {
                console.on_click(*key, library, activity)
            }
            _ => return false,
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
        if !self.focused && self.activity.any_live() {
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
            Some(ConsoleAction::Resume(id)) => {
                self.await_resume(id.clone(), true);
                self.ask_watcher(id, Ask::Resume);
            }
            Some(ConsoleAction::CloseGame(id)) => self.ask_watcher(id, Ask::Close),
            // Raising the game's window needs its id, which only the watcher
            // of a paused game holds: leaving console mode uncovers it.
            Some(ConsoleAction::GoToGame(_)) => self.leave_console(false, cx),
            Some(ConsoleAction::Manage) => self.leave_console(true, cx),
            Some(ConsoleAction::Options(id)) => {
                self.leave_console(true, cx);
                self.go(Page::Program(id), cx);
            }
        }
        cx.redraw();
    }

    fn ask_watcher(&self, id: ProgramId, ask: Ask) {
        self.spawn("pirita-ask", move |_| {
            let runtime = match celestina_core::xdg::runtime_dir() {
                Ok(runtime) => runtime,
                Err(error) => {
                    eprintln!("pirita: no runtime folder: {error}");
                    return;
                }
            };
            if let Err(error) = live::request(&runtime, &id, ask) {
                eprintln!("pirita: cannot reach the game's watcher: {error}");
            }
        });
    }
}
